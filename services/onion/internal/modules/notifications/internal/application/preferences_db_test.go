package application_test

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/notifications/internal/application"
	"github.com/voxire/onion/internal/modules/notifications/internal/domain"
	"github.com/voxire/onion/internal/modules/notifications/internal/infrastructure"
	"github.com/voxire/onion/internal/modules/organization/scopes"
	"github.com/voxire/onion/internal/testutil"
)

const (
	prefOwner    int64 = 1001
	prefStranger int64 = 1002
	statusEvent        = "flow.task.status_changed"
	assignEvent        = "flow.task.assigned"
)

// newBusiness gives a test its own business owned by prefOwner, so workspace
// defaults set here never reach other tests that share the fixture business.
func newBusiness(ctx context.Context, t *testing.T, db *sql.DB) int64 {
	t.Helper()
	result, err := db.ExecContext(ctx, `INSERT INTO businesses (name, owner_id, is_active) VALUES (?, ?, TRUE)`,
		fmt.Sprintf("notification-prefs-%d", time.Now().UnixNano()), prefOwner)
	if err != nil {
		t.Fatalf("create business: %v", err)
	}
	id, err := result.LastInsertId()
	if err != nil {
		t.Fatalf("business id: %v", err)
	}
	t.Cleanup(func() {
		bg := context.Background()
		for _, table := range []string{"hub_notifications", "hub_notification_preferences", "hub_notification_defaults", "hub_notification_settings", "hub_notification_mutes", "hub_notification_unsubscribe_tokens",
			"hub_notification_follows", "hub_notification_levels", "hub_notification_keywords", "hub_notification_important_people"} {
			_, _ = db.ExecContext(bg, "DELETE FROM "+table+" WHERE business_id = ?", id)
		}
		_, _ = db.ExecContext(bg, "DELETE FROM businesses WHERE id = ?", id)
	})
	return id
}

func newPrefService(db *sql.DB) *application.Service {
	svc := application.NewService(context.Background(), infrastructure.NewRepository(db))
	svc.SetMemberDirectory(scopes.NewReader(db))
	return svc
}

func notifyOwner(ctx context.Context, t *testing.T, svc *application.Service, businessID int64, eventType string, subjectID int64) int {
	t.Helper()
	created, err := svc.Notify(ctx, domain.Event{
		BusinessID: businessID, App: "flow", EventType: eventType, Title: "Something happened",
		SubjectType: "task", SubjectID: subjectID, SubjectTitle: "Count the till", ContextLabel: "Launch",
		Recipients: []int64{prefOwner},
	})
	if err != nil {
		t.Fatalf("Notify %s: %v", eventType, err)
	}
	return created
}

func TestNotifyFollowsOwnThenWorkspaceThenBuiltInChoice(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	svc := newPrefService(db)
	business := newBusiness(ctx, t, db)

	// Followers hear about status changes, so they are on unless someone
	// turns them off.
	if got := notifyOwner(ctx, t, svc, business, statusEvent, 1); got != 1 {
		t.Fatalf("status change stored %d rows, want 1: it is on by default", got)
	}

	if err := svc.SaveWorkspaceDefaults(ctx, business, prefOwner, []domain.Preference{
		{EventType: statusEvent, Channel: domain.ChannelInApp, Enabled: false},
	}); err != nil {
		t.Fatalf("SaveWorkspaceDefaults: %v", err)
	}
	if got := notifyOwner(ctx, t, svc, business, statusEvent, 2); got != 0 {
		t.Fatalf("status change stored %d rows, want 0 once the workspace turned it off", got)
	}

	if err := svc.SavePreferences(ctx, business, prefOwner, []domain.Preference{
		{EventType: statusEvent, Channel: domain.ChannelInApp, Enabled: true},
	}, nil); err != nil {
		t.Fatalf("SavePreferences: %v", err)
	}
	if got := notifyOwner(ctx, t, svc, business, statusEvent, 3); got != 1 {
		t.Fatalf("status change stored %d rows, want 1 after the person turned it on", got)
	}

	// Their own choice in one business does not follow them into another.
	other := newBusiness(ctx, t, db)
	if err := svc.SaveWorkspaceDefaults(ctx, other, prefOwner, []domain.Preference{
		{EventType: statusEvent, Channel: domain.ChannelInApp, Enabled: false},
	}); err != nil {
		t.Fatalf("SaveWorkspaceDefaults other: %v", err)
	}
	if got := notifyOwner(ctx, t, svc, other, statusEvent, 4); got != 0 {
		t.Fatalf("other business stored %d rows, want 0", got)
	}

	// Reset brings back the workspace default.
	if err := svc.ResetPreferences(ctx, business, prefOwner); err != nil {
		t.Fatalf("ResetPreferences: %v", err)
	}
	if got := notifyOwner(ctx, t, svc, business, statusEvent, 5); got != 0 {
		t.Fatalf("status change stored %d rows after reset, want 0", got)
	}
}

func TestEmailAndPushChoicesDoNotGateInApp(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	svc := newPrefService(db)
	business := newBusiness(ctx, t, db)

	if err := svc.SavePreferences(ctx, business, prefOwner, []domain.Preference{
		{EventType: assignEvent, Channel: domain.ChannelEmail, Enabled: false},
		{EventType: assignEvent, Channel: domain.ChannelPush, Enabled: false},
	}, nil); err != nil {
		t.Fatalf("SavePreferences: %v", err)
	}
	if got := notifyOwner(ctx, t, svc, business, assignEvent, 1); got != 1 {
		t.Fatalf("assignment stored %d rows, want 1: only in-app decides the bell", got)
	}
}

func TestGetPreferencesNamesWhereEachChoiceCameFrom(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	svc := newPrefService(db)
	business := newBusiness(ctx, t, db)

	if err := svc.SaveWorkspaceDefaults(ctx, business, prefOwner, []domain.Preference{
		{EventType: assignEvent, Channel: domain.ChannelEmail, Enabled: false},
	}); err != nil {
		t.Fatalf("SaveWorkspaceDefaults: %v", err)
	}
	if err := svc.SavePreferences(ctx, business, prefOwner, []domain.Preference{
		{EventType: statusEvent, Channel: domain.ChannelInApp, Enabled: false},
	}, nil); err != nil {
		t.Fatalf("SavePreferences: %v", err)
	}

	prefs, err := svc.GetPreferences(ctx, business, prefOwner)
	if err != nil {
		t.Fatalf("GetPreferences: %v", err)
	}
	if want := len(domain.Catalog) * len(domain.Channels); len(prefs.Mine) != want || len(prefs.Workspace) != want {
		t.Fatalf("got %d mine and %d workspace choices, want %d each", len(prefs.Mine), len(prefs.Workspace), want)
	}
	find := func(list []domain.EffectivePreference, event, channel string) domain.EffectivePreference {
		for _, p := range list {
			if p.EventType == event && p.Channel == channel {
				return p
			}
		}
		t.Fatalf("no %s on %s", event, channel)
		return domain.EffectivePreference{}
	}
	if p := find(prefs.Mine, assignEvent, domain.ChannelEmail); p.Enabled || p.Source != domain.SourceWorkspace {
		t.Errorf("assigned/email = %+v, want off from the workspace", p)
	}
	if p := find(prefs.Mine, statusEvent, domain.ChannelInApp); p.Enabled || p.Source != domain.SourceUser || !p.Workspace {
		t.Errorf("status/in_app = %+v, want off by the person over an on default", p)
	}
	if p := find(prefs.Mine, assignEvent, domain.ChannelPush); !p.Enabled || p.Source != domain.SourceBuiltIn {
		t.Errorf("assigned/push = %+v, want the built-in on", p)
	}
	if prefs.Delivery != domain.DefaultDeliverySettings() {
		t.Errorf("delivery = %+v, want the defaults before anything is saved", prefs.Delivery)
	}
}

func TestPreferenceValidation(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	svc := newPrefService(db)
	business := newBusiness(ctx, t, db)

	bad := map[string][]domain.Preference{
		"unknown event":   {{EventType: "flow.task.exploded", Channel: domain.ChannelInApp, Enabled: true}},
		"unknown channel": {{EventType: assignEvent, Channel: "sms", Enabled: true}},
	}
	for name, prefs := range bad {
		if err := svc.SavePreferences(ctx, business, prefOwner, prefs, nil); !errors.Is(err, application.ErrInvalidPreference) {
			t.Errorf("%s: SavePreferences error = %v, want ErrInvalidPreference", name, err)
		}
		if err := svc.SaveWorkspaceDefaults(ctx, business, prefOwner, prefs); !errors.Is(err, application.ErrInvalidPreference) {
			t.Errorf("%s: SaveWorkspaceDefaults error = %v, want ErrInvalidPreference", name, err)
		}
	}

	good := domain.DefaultDeliverySettings()
	good.EmailMode, good.Timezone, good.QuietEnabled, good.QuietDays = domain.EmailDigest, "Asia/Beirut", true, 0b0111110
	if err := svc.SavePreferences(ctx, business, prefOwner, nil, &good); err != nil {
		t.Fatalf("SavePreferences delivery: %v", err)
	}
	prefs, err := svc.GetPreferences(ctx, business, prefOwner)
	if err != nil {
		t.Fatalf("GetPreferences: %v", err)
	}
	if prefs.Delivery != good {
		t.Errorf("delivery = %+v, want %+v", prefs.Delivery, good)
	}

	for name, mutate := range map[string]func(*domain.DeliverySettings){
		"email mode": func(d *domain.DeliverySettings) { d.EmailMode = "hourly" },
		"time zone":  func(d *domain.DeliverySettings) { d.Timezone = "Mars/Olympus" },
		"digest":     func(d *domain.DeliverySettings) { d.DigestTime = "25:00" },
		"quiet end":  func(d *domain.DeliverySettings) { d.QuietEnd = "8am" },
		"days":       func(d *domain.DeliverySettings) { d.QuietDays = 200 },
	} {
		d := good
		mutate(&d)
		if err := svc.SavePreferences(ctx, business, prefOwner, nil, &d); !errors.Is(err, application.ErrInvalidPreference) {
			t.Errorf("%s: error = %v, want ErrInvalidPreference", name, err)
		}
	}
}

func ownRowID(ctx context.Context, t *testing.T, db *sql.DB, business, subjectID int64) int64 {
	t.Helper()
	var id int64
	if err := db.QueryRowContext(ctx, `
		SELECT id FROM hub_notifications WHERE business_id = ? AND user_id = ? AND subject_id = ? ORDER BY id DESC LIMIT 1`,
		business, prefOwner, subjectID).Scan(&id); err != nil {
		t.Fatalf("read row: %v", err)
	}
	return id
}

func TestMutingATaskFromOwnNotification(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	svc := newPrefService(db)
	business := newBusiness(ctx, t, db)
	notifyOwner(ctx, t, svc, business, assignEvent, 77)
	rowID := ownRowID(ctx, t, db, business, 77)

	// Someone else cannot mute through the owner's notification.
	if err := svc.MuteSubject(ctx, business, prefStranger, rowID); !errors.Is(err, application.ErrNotificationNotFound) {
		t.Fatalf("stranger MuteSubject error = %v, want ErrNotificationNotFound", err)
	}
	if err := svc.MuteSubject(ctx, business, prefOwner, rowID); err != nil {
		t.Fatalf("MuteSubject: %v", err)
	}
	if err := svc.MuteSubject(ctx, business, prefOwner, rowID); err != nil {
		t.Fatalf("muting twice: %v", err)
	}
	if got := notifyOwner(ctx, t, svc, business, "flow.task.mentioned", 77); got != 0 {
		t.Fatalf("muted task stored %d rows, want 0", got)
	}
	if got := notifyOwner(ctx, t, svc, business, "flow.task.mentioned", 78); got != 1 {
		t.Fatalf("another task stored %d rows, want 1", got)
	}

	muted, err := svc.ListMuted(ctx, business, prefOwner)
	if err != nil {
		t.Fatalf("ListMuted: %v", err)
	}
	if len(muted.Mutes) != 1 || muted.Mutes[0].SubjectID != 77 || muted.Mutes[0].SubjectTitle != "Count the till" {
		t.Fatalf("mutes = %+v, want task 77 with its title", muted.Mutes)
	}

	if err := svc.Unmute(ctx, business, prefOwner, "flow", "task", 77); err != nil {
		t.Fatalf("Unmute: %v", err)
	}
	if got := notifyOwner(ctx, t, svc, business, "flow.task.mentioned", 77); got != 1 {
		t.Fatalf("unmuted task stored %d rows, want 1", got)
	}
}

func TestSnoozeHidesUntilLaterAndComesBackUnread(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	svc := newPrefService(db)
	business := newBusiness(ctx, t, db)
	notifyOwner(ctx, t, svc, business, assignEvent, 91)
	rowID := ownRowID(ctx, t, db, business, 91)
	if err := svc.MarkRead(ctx, business, prefOwner, rowID); err != nil {
		t.Fatalf("MarkRead: %v", err)
	}
	now := time.Now()

	for name, until := range map[string]time.Time{"past": now.Add(-time.Minute), "too far": now.Add(31 * 24 * time.Hour)} {
		if err := svc.Snooze(ctx, business, prefOwner, rowID, &until, now); !errors.Is(err, application.ErrInvalidPreference) {
			t.Errorf("%s: Snooze error = %v, want ErrInvalidPreference", name, err)
		}
	}
	tomorrow := now.Add(24 * time.Hour)
	if err := svc.Snooze(ctx, business, prefStranger, rowID, &tomorrow, now); !errors.Is(err, application.ErrNotificationNotFound) {
		t.Fatalf("stranger Snooze error = %v, want ErrNotificationNotFound", err)
	}
	if err := svc.Snooze(ctx, business, prefOwner, rowID, &tomorrow, now); err != nil {
		t.Fatalf("Snooze: %v", err)
	}

	page, err := svc.ListPage(ctx, business, prefOwner, domain.ListFilter{}, 50, "")
	if err != nil {
		t.Fatalf("ListPage: %v", err)
	}
	for _, n := range page.Notifications {
		if n.ID == rowID {
			t.Fatal("a snoozed notification is still listed")
		}
	}
	muted, err := svc.ListMuted(ctx, business, prefOwner)
	if err != nil {
		t.Fatalf("ListMuted: %v", err)
	}
	if len(muted.Snoozed) != 1 || muted.Snoozed[0].ID != rowID || muted.Snoozed[0].SnoozedUntil == nil {
		t.Fatalf("snoozed = %+v, want the row with its time", muted.Snoozed)
	}

	// Bringing it back now shows it again, unread.
	if err := svc.Snooze(ctx, business, prefOwner, rowID, nil, now); err != nil {
		t.Fatalf("unsnooze: %v", err)
	}
	page, err = svc.ListPage(ctx, business, prefOwner, domain.ListFilter{}, 50, "")
	if err != nil {
		t.Fatalf("ListPage: %v", err)
	}
	var back *domain.Notification
	for i := range page.Notifications {
		if page.Notifications[i].ID == rowID {
			back = &page.Notifications[i]
		}
	}
	if back == nil || back.IsRead {
		t.Fatalf("after unsnooze the row is %+v, want listed and unread", back)
	}
}
