package application

import (
	"context"
	"errors"
	"strconv"
	"testing"

	"github.com/voxire/onion/internal/modules/notifications/internal/domain"
)

type fakeEvents struct {
	stored []domain.Notification
	seen   map[string]bool
	err    error
}

func (f *fakeEvents) CreateEvent(_ context.Context, n domain.Notification) (bool, error) {
	if f.err != nil {
		return false, f.err
	}
	if f.seen == nil {
		f.seen = map[string]bool{}
	}
	key := n.DedupeKey + "|" + strconv.FormatInt(n.UserID, 10)
	if n.DedupeKey != "" && f.seen[key] {
		return false, nil
	}
	f.seen[key] = true
	f.stored = append(f.stored, n)
	return true, nil
}

func (f *fakeEvents) ListApp(context.Context, int64, int64, string, int32, int32) ([]domain.Notification, int64, error) {
	return nil, 0, nil
}

func (f *fakeEvents) MarkAllAppRead(context.Context, int64, int64, string) error { return nil }

type fakeMembers struct {
	owner    int64
	ownerErr error
	members  map[int64]bool
	checkErr error
}

func (f fakeMembers) ActiveBusinessOwner(context.Context, int64) (int64, error) {
	return f.owner, f.ownerErr
}

func (f fakeMembers) IsBusinessUser(_ context.Context, _ int64, userID int64) (bool, error) {
	return f.members[userID], f.checkErr
}

func newNotifyService(events *fakeEvents, members MemberDirectory) *Service {
	return &Service{repo: &mockRepo{}, events: events, members: members}
}

func validEvent(recipients ...int64) domain.Event {
	return domain.Event{
		BusinessID: 20, App: "flow", EventType: "flow.task.assigned", Type: "assigned",
		ActorID: 7, Title: "Assigned to you", Recipients: recipients,
	}
}

func TestNotifySkipsActorDuplicatesAndFormerMembers(t *testing.T) {
	events := &fakeEvents{}
	members := fakeMembers{owner: 99, members: map[int64]bool{7: true, 30: true, 31: true}}
	svc := newNotifyService(events, members)

	// 7 is the actor, 30 appears twice, 32 left the business, 0 is not a user.
	created, err := svc.Notify(context.Background(), validEvent(7, 30, 30, 31, 32, 0))
	if err != nil {
		t.Fatalf("Notify: %v", err)
	}
	if created != 2 || len(events.stored) != 2 {
		t.Fatalf("created %d rows (%d stored), want 2", created, len(events.stored))
	}
	for _, n := range events.stored {
		if n.UserID != 30 && n.UserID != 31 {
			t.Errorf("stored a row for user %d", n.UserID)
		}
		if n.OwnerID != 99 || n.BusinessID != 20 || n.App != "flow" || n.EventType != "flow.task.assigned" {
			t.Errorf("stored row lost its tenant or event identity: %+v", n)
		}
	}
}

func TestNotifyCountsOnlyNewRowsForARepeatedDedupeKey(t *testing.T) {
	events := &fakeEvents{}
	svc := newNotifyService(events, fakeMembers{owner: 1, members: map[int64]bool{30: true}})
	event := validEvent(30)
	event.DedupeKey = "flow.task.overdue:55:2026-11-28"

	if created, err := svc.Notify(context.Background(), event); err != nil || created != 1 {
		t.Fatalf("first Notify = %d, %v; want 1, nil", created, err)
	}
	if created, err := svc.Notify(context.Background(), event); err != nil || created != 0 {
		t.Fatalf("retried Notify = %d, %v; want 0, nil", created, err)
	}
}

func TestNotifyDefaultsTheDisplayType(t *testing.T) {
	events := &fakeEvents{}
	svc := newNotifyService(events, fakeMembers{owner: 1, members: map[int64]bool{30: true}})
	event := validEvent(30)
	event.Type = ""
	if _, err := svc.Notify(context.Background(), event); err != nil {
		t.Fatalf("Notify: %v", err)
	}
	if events.stored[0].Type != "info" {
		t.Errorf("type = %q, want info", events.stored[0].Type)
	}
}

func TestNotifyRejectsIncompleteEvents(t *testing.T) {
	svc := newNotifyService(&fakeEvents{}, fakeMembers{owner: 1})
	for name, mutate := range map[string]func(*domain.Event){
		"business":   func(e *domain.Event) { e.BusinessID = 0 },
		"app":        func(e *domain.Event) { e.App = "" },
		"event type": func(e *domain.Event) { e.EventType = "" },
		"title":      func(e *domain.Event) { e.Title = "" },
	} {
		event := validEvent(30)
		mutate(&event)
		if _, err := svc.Notify(context.Background(), event); err == nil {
			t.Errorf("missing %s: want an error", name)
		}
	}
}

func TestNotifyFailsClosedWhenItCannotCheckMembership(t *testing.T) {
	boom := errors.New("db down")
	events := &fakeEvents{}
	svc := newNotifyService(events, fakeMembers{owner: 1, checkErr: boom})
	if _, err := svc.Notify(context.Background(), validEvent(30)); !errors.Is(err, boom) {
		t.Fatalf("err = %v, want the membership error", err)
	}
	if len(events.stored) != 0 {
		t.Fatal("stored a notification without confirming membership")
	}
}

func TestNotifyErrorsForAnInactiveBusiness(t *testing.T) {
	svc := newNotifyService(&fakeEvents{}, fakeMembers{ownerErr: errors.New("no rows")})
	if _, err := svc.Notify(context.Background(), validEvent(30)); err == nil {
		t.Fatal("want an error when the business owner cannot be resolved")
	}
}

func TestNotifyRequiresWiring(t *testing.T) {
	svc := &Service{repo: &mockRepo{}}
	if _, err := svc.Notify(context.Background(), validEvent(30)); !errors.Is(err, ErrNotConfigured) {
		t.Fatalf("err = %v, want ErrNotConfigured", err)
	}
}
