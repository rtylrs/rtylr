package api

import (
	"context"
	"errors"
	"net/http"
	"testing"

	"github.com/voxire/onion/internal/modules/pos/reasons/internal/application"
	"github.com/voxire/onion/internal/modules/pos/reasons/internal/domain"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/platform/tenant"
	posreasonv1 "github.com/voxire/voxie/gen/go/pos/reason/v1"
)

const callerBusinessID int64 = 9

// memberOf puts every caller in callerBusinessID, as Organization would for
// a member of that business, so only the permission check can refuse.
type memberOf struct{}

func (memberOf) ActiveBusinessOwner(context.Context, int64) (int64, error) {
	return callerBusinessID, nil
}

func (memberOf) UserBusiness(context.Context, int64, int64) (int64, error) {
	return callerBusinessID, nil
}

// recordingRepo keeps what reached storage.
type recordingRepo struct {
	readBusiness int64
	saved        *domain.SaveInput
}

func (r *recordingRepo) Get(_ context.Context, businessID int64, kind string) (domain.List, error) {
	r.readBusiness = businessID
	return domain.Defaults(kind), nil
}

func (r *recordingRepo) Save(_ context.Context, input domain.SaveInput) (domain.List, error) {
	r.saved = &input
	return domain.List{Kind: input.Kind, Version: input.BaseVersion + 1, Reasons: input.Reasons}, nil
}

func signedIn(permissions ...string) context.Context {
	return authPkg.WithAuthUser(context.Background(), &authPkg.AuthUser{
		UserID: 7, BusinessID: 9,
		EffectiveAccess: &authorization.EffectiveAccess{DashPermissions: permissions},
	})
}

func isStatus(err error, status int) bool {
	var httpErr *onekiterrors.Error
	return errors.As(err, &httpErr) && int(httpErr.GetStatusCode()) == status
}

func TestSavingReasonsNeedsTheBusinessSettingsPermission(t *testing.T) {
	t.Cleanup(tenant.SetScopeResolver(memberOf{}))
	repo := &recordingRepo{}
	api := NewReasonAPI(application.NewService(repo))
	save := &posreasonv1.SaveReasonListRequest{Kind: "void", Body: &posreasonv1.SaveReasonListBody{
		Reasons: []*posreasonv1.SaveReason{{Label: strPtr("Spilled drink")}},
	}}

	if _, err := api.SaveReasonList(signedIn("hub:business:settings:view"), save); !isStatus(err, http.StatusForbidden) {
		t.Fatalf("save with view only = %v, want forbidden", err)
	}
	if repo.saved != nil {
		t.Fatalf("a refused save reached storage: %+v", repo.saved)
	}

	if _, err := api.SaveReasonList(signedIn(ManagePermission), save); err != nil {
		t.Fatalf("save with the settings permission: %v", err)
	}
	if repo.saved == nil || repo.saved.BusinessID != callerBusinessID || repo.saved.UserID != 7 {
		t.Fatalf("saved = %+v, want business %d by user 7", repo.saved, callerBusinessID)
	}
}

func TestEveryMemberReadsTheirBusinessReasons(t *testing.T) {
	t.Cleanup(tenant.SetScopeResolver(memberOf{}))
	repo := &recordingRepo{}
	api := NewReasonAPI(application.NewService(repo))

	got, err := api.GetReasonList(signedIn(), &posreasonv1.GetReasonListRequest{Kind: "refund"})
	if err != nil {
		t.Fatalf("a member with no settings permission reads: %v", err)
	}
	if builtIn := got.GetList().GetBuiltIn(); len(builtIn) != 5 || builtIn[0] != "customer_complaint" {
		t.Fatalf("built-in refund reasons = %v, want all five in order", builtIn)
	}
	if repo.readBusiness != callerBusinessID || got.GetList().GetVersion() != 0 || len(got.GetList().GetReasons()) == 0 {
		t.Fatalf("read business %d = %+v, want business %d's built-in reasons", repo.readBusiness, got.GetList(), callerBusinessID)
	}
	if _, err := api.GetReasonList(signedIn(), &posreasonv1.GetReasonListRequest{Kind: "waste"}); !isStatus(err, http.StatusNotFound) {
		t.Fatalf("an unknown list = %v, want not found", err)
	}
	if _, err := api.GetReasonList(context.Background(), &posreasonv1.GetReasonListRequest{Kind: "void"}); !isStatus(err, http.StatusForbidden) {
		t.Fatalf("no signed-in user = %v, want forbidden", err)
	}
}

// The cash list is guarded like the others: only whoever manages the business
// settings saves it, and a cashier reads it.
func TestWhoMayReadAndSaveTheCashReasons(t *testing.T) {
	t.Cleanup(tenant.SetScopeResolver(memberOf{}))
	role := func(change func(*authorization.EffectiveAccess)) context.Context {
		ctx := signedIn()
		user, _ := authPkg.GetAuthUser(ctx)
		change(user.EffectiveAccess)
		return ctx
	}
	for _, tc := range []struct {
		name string
		ctx  context.Context
		save bool
	}{
		{"the owner", role(func(a *authorization.EffectiveAccess) { a.IsOwner = true }), true},
		{"an admin", role(func(a *authorization.EffectiveAccess) { a.IsAdmin = true }), true},
		{"a member who manages settings", signedIn(ManagePermission), true},
		{"a member who only views settings", signedIn("hub:business:settings:view"), false},
		{"a cashier", role(func(a *authorization.EffectiveAccess) {
			a.Apps = []authorization.EffectiveAppAccess{{AppID: authorization.AppPOS, Licensed: true, HasAccess: true, Permissions: []string{"pos:register:use"}}}
		}), false},
	} {
		t.Run(tc.name, func(t *testing.T) {
			repo := &recordingRepo{}
			api := NewReasonAPI(application.NewService(repo))
			got, err := api.GetReasonList(tc.ctx, &posreasonv1.GetReasonListRequest{Kind: "cash"})
			if err != nil || len(got.GetList().GetReasons()) == 0 || repo.readBusiness != callerBusinessID {
				t.Fatalf("read = %+v, %v, want their own business's list", got.GetList(), err)
			}
			_, err = api.SaveReasonList(tc.ctx, &posreasonv1.SaveReasonListRequest{Kind: "cash", Body: &posreasonv1.SaveReasonListBody{
				Reasons: []*posreasonv1.SaveReason{{Label: strPtr("Bank run")}},
			}})
			if tc.save && (err != nil || repo.saved == nil || repo.saved.BusinessID != callerBusinessID) {
				t.Fatalf("save = %v, stored %+v", err, repo.saved)
			}
			if !tc.save && (!isStatus(err, http.StatusForbidden) || repo.saved != nil) {
				t.Fatalf("save = %v, stored %+v, want it refused", err, repo.saved)
			}
		})
	}
}

func strPtr(s string) *string { return &s }
