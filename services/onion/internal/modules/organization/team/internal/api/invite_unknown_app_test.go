package api

import (
	"context"
	"errors"
	"fmt"
	"net/http"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/organization/team/internal/application"
	moduleinfra "github.com/voxire/onion/internal/modules/organization/team/internal/infrastructure"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/testutil"
	hubteaminvitationsv1 "github.com/voxire/voxie/gen/go/hub/team/invitations/v1"
)

// An app that does not exist is the sender's mistake, and nobody is created for it.
func TestInviteUserNamesAnUnknownApp(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	actorID, businessID := seedBulkInviteTenant(t, db)
	api := NewInvitationsAPI(application.NewService(ctx, moduleinfra.NewRepository(db)))
	owner := authPkg.WithAuthUser(ctx, &authPkg.AuthUser{
		UserID: actorID, BusinessID: businessID,
		EffectiveAccess: &authorization.EffectiveAccess{IsOwner: true, DashPermissions: []string{"hub:team:invite"}},
	})

	invitee := fmt.Sprintf("unknown-app-%d@test.local", time.Now().UnixNano())
	_, err := api.InviteUser(owner, &hubteaminvitationsv1.InviteUserRequest{
		Email: invitee, FullName: "Basma Example", MemberType: "member", LicensedAppIds: []string{"pos", "made-up"},
	})
	var refused *onekiterrors.Error
	if !errors.As(err, &refused) {
		t.Fatalf("InviteUser error = %v, want an answer for the sender", err)
	}
	if refused.HTTPStatusCode() != http.StatusBadRequest || refused.GetMessage() != "Unknown app: made-up" {
		t.Fatalf("InviteUser answered %d %q, want 400 \"Unknown app: made-up\"", refused.HTTPStatusCode(), refused.GetMessage())
	}
	var created int
	if err := db.QueryRowContext(ctx, "SELECT COUNT(*) FROM users WHERE email = ?", invitee).Scan(&created); err != nil {
		t.Fatalf("count accounts: %v", err)
	}
	if created != 0 {
		t.Fatal("an account was created for a refused invitation")
	}
}
