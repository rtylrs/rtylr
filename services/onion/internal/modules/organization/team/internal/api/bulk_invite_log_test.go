package api

import (
	"bytes"
	"context"
	"errors"
	"fmt"
	"log/slog"
	"strings"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/organization/team/internal/application"
	moduleinfra "github.com/voxire/onion/internal/modules/organization/team/internal/infrastructure"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/testutil"
	hubteaminvitationsv1 "github.com/voxire/voxie/gen/go/hub/team/invitations/v1"
)

type failingEmailNotifications struct{ testEmailNotifications }

func (failingEmailNotifications) QueueInvite(context.Context, application.InviteEmail) error {
	return errors.New("queue is down")
}

// The log says which account the email failed for, not whose address it is.
func TestBulkInviteKeepsTheAddressOutOfTheLog(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	actorID, businessID := seedBulkInviteTenant(t, db)
	service := application.NewService(ctx, moduleinfra.NewRepository(db)).WithEmailNotifications(failingEmailNotifications{})

	var log bytes.Buffer
	owner := authPkg.WithAuthUser(logger.WithLogger(ctx, slog.New(slog.NewJSONHandler(&log, nil))), &authPkg.AuthUser{
		UserID: actorID, BusinessID: businessID,
		EffectiveAccess: &authorization.EffectiveAccess{IsOwner: true, DashPermissions: []string{"hub:team:invite"}},
	})
	invitee := fmt.Sprintf("bulk-log-%d@test.local", time.Now().UnixNano())
	response, err := NewInvitationsAPI(service).BulkInvite(owner, &hubteaminvitationsv1.BulkInviteRequest{
		Emails: []string{invitee}, MemberType: "member",
	})
	if err != nil || len(response.Results) != 1 || response.Results[0].UserId == 0 {
		t.Fatalf("BulkInvite = %+v, %v, want one invited person", response, err)
	}
	userID := response.Results[0].UserId
	t.Cleanup(func() {
		if err := moduleinfra.NewRepository(db).DeleteInvitedUser(ctx, businessID, userID); err != nil {
			t.Errorf("clean up invited person: %v", err)
		}
	})

	if !strings.Contains(log.String(), fmt.Sprintf(`"user_id":%d`, userID)) {
		t.Errorf("the log does not say whose email failed:\n%s", log.String())
	}
	if strings.Contains(log.String(), invitee) {
		t.Errorf("the log carries the invited address:\n%s", log.String())
	}
}
