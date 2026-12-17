package api

import (
	"context"
	"errors"
	"net/http"
	"testing"

	"github.com/voxire/onion/internal/modules/notifications/internal/application"
	"github.com/voxire/onion/internal/modules/notifications/internal/infrastructure"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/platform/tenant"
	"github.com/voxire/onion/internal/testutil"
	hubnotificationv1 "github.com/voxire/voxie/gen/go/hub/notification/v1"
)

const (
	needsBusinessA int64 = 886101
	needsBusinessB int64 = 886102
	needsPersonA   int64 = 886103
	needsPersonB   int64 = 886104
)

type sessionBusiness struct{}

func (sessionBusiness) UserBusiness(_ context.Context, businessID, _ int64) (int64, error) {
	return businessID, nil
}

func (sessionBusiness) ActiveBusinessOwner(context.Context, int64) (int64, error) {
	return needsPersonA, nil
}

// The business and the person come from the session; the request cannot name
// either, so each session sees its own list and its own count.
func TestListNeedsYouAnswersForTheSession(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	wipe := func() {
		_, _ = db.ExecContext(ctx, "DELETE FROM hub_notifications WHERE business_id IN (?, ?)", needsBusinessA, needsBusinessB)
	}
	wipe()
	t.Cleanup(wipe)
	t.Cleanup(tenant.SetScopeResolver(sessionBusiness{}))

	for _, row := range []struct {
		business, person int64
		title            string
		needsAction      bool
	}{
		{needsBusinessA, needsPersonA, "mine", true},
		{needsBusinessA, needsPersonA, "only an update", false},
		{needsBusinessA, needsPersonB, "someone else's", true},
		{needsBusinessB, needsPersonA, "mine elsewhere", true},
	} {
		if _, err := db.ExecContext(ctx,
			"INSERT INTO hub_notifications (owner_id, business_id, user_id, title, needs_action) VALUES (?, ?, ?, ?, ?)",
			needsPersonA, row.business, row.person, row.title, row.needsAction); err != nil {
			t.Fatalf("insert: %v", err)
		}
	}

	api := NewNotificationAPI(application.NewService(ctx, infrastructure.NewRepository(db)))
	yes := true
	for _, tc := range []struct {
		business, person int64
		want             string
	}{
		{needsBusinessA, needsPersonA, "mine"},
		{needsBusinessA, needsPersonB, "someone else's"},
		{needsBusinessB, needsPersonA, "mine elsewhere"},
	} {
		session := authPkg.WithAuthUser(ctx, &authPkg.AuthUser{BusinessID: tc.business, UserID: tc.person})
		resp, err := api.ListNotifications(session, &hubnotificationv1.ListNotificationsRequest{NeedsYou: &yes})
		if err != nil {
			t.Fatalf("%s: %v", tc.want, err)
		}
		if len(resp.Notifications) != 1 || resp.Notifications[0].Title != tc.want || resp.NeedsYouCount != 1 {
			t.Errorf("%s: got %d rows and count %d", tc.want, len(resp.Notifications), resp.NeedsYouCount)
		}
	}

	session := authPkg.WithAuthUser(ctx, &authPkg.AuthUser{BusinessID: needsBusinessA, UserID: needsPersonA})
	_, err := api.ListNotifications(session, &hubnotificationv1.ListNotificationsRequest{NeedsYou: &yes, Done: &yes})
	var refused *onekiterrors.Error
	if !errors.As(err, &refused) || int(refused.GetStatusCode()) != http.StatusBadRequest {
		t.Errorf("needs_you with done: got %v, want a 400", err)
	}
}
