package workspaces

import (
	"context"
	"errors"
	"fmt"
	"net/http"
	"testing"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/application"
	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/infrastructure"
	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/testsupport"
	"github.com/voxire/onion/internal/platform/hubprofile"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/testutil"
)

type failingProfiles struct{ err error }

func (p failingProfiles) GetProfile(context.Context, int64, int64) (hubprofile.Profile, error) {
	return hubprofile.Profile{}, p.err
}

// labelLookup is the real repository with a label lookup that can fail.
type labelLookup struct {
	*infrastructure.Repository
	err error
}

func (r labelLookup) CountLabelsInBusiness(ctx context.Context, businessID int64, ids []int64) (int64, error) {
	if r.err != nil {
		return 0, r.err
	}
	return r.Repository.CountLabelsInBusiness(ctx, businessID, ids)
}

// Only a person who really is not in the business is called not found. A lookup
// that failed says nothing about them, so it stays an internal error.
func TestCreateTaskToolTellsAFailedLookupFromAMissingPerson(t *testing.T) {
	db := testutil.OpenDB(t)
	testutil.GrantBusinessAccess(t, db, toolHome, toolOwner, toolColleague)
	ctx := asToolUser(toolOwner, toolHome, "flow:tasks:create", "flow:tasks:assign")
	down := errors.New("dial tcp 10.0.0.1: connection refused")

	assigned := map[string]any{"title": "Call", "assignee_id": toolColleague}
	labelled := map[string]any{"title": "Call", "labels": []any{int64(999999999)}}
	for _, tc := range []struct {
		name   string
		lookup error
		labels error
		input  map[string]any
		public string
		cause  error
	}{
		{"no such user", hubprofile.ErrUserNotFound, nil, assigned, "That assignee was not found in this business", nil},
		{"in another business", fmt.Errorf("%w: permission denied", hubprofile.ErrNotInBusiness), nil, assigned, "That assignee was not found in this business", nil},
		{"the lookup failed", down, nil, assigned, "", down},
		{"no such label", nil, nil, labelled, "One or more labels were not found", nil},
		{"the label lookup failed", nil, down, labelled, "", down},
	} {
		t.Run(tc.name, func(t *testing.T) {
			service := application.NewService(ctx, labelLookup{testsupport.NewRepository(db), tc.labels})
			service.SetHubProfileResolver(failingProfiles{err: tc.lookup})
			m := &Module{service: service}
			_, _, described := m.DescribeCaretTool(ctx, createTaskToolName, tc.input)
			_, _, ran := m.ExecuteCaretTool(ctx, createTaskToolName, tc.input)
			for step, err := range map[string]error{"describe": described, "run": ran} {
				var public *onekiterrors.Error
				isPublic := errors.As(err, &public)
				if tc.public != "" && (!isPublic || public.HTTPStatusCode() != http.StatusBadRequest || public.GetMessage() != tc.public) {
					t.Errorf("%s: err = %v, want the public message %q", step, err, tc.public)
				}
				if tc.cause != nil && (isPublic || !errors.Is(err, tc.cause)) {
					t.Errorf("%s: err = %v (public %v), want an internal error that keeps %v", step, err, isPublic, tc.cause)
				}
			}
		})
	}
}
