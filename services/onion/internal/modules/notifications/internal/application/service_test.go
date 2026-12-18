package application

import (
	"context"
	"errors"
	"testing"

	"github.com/voxire/onion/internal/modules/notifications/internal/domain"
)

type mockRepo struct {
	list      []domain.Notification
	createErr error
	mrErr     error
	maErr     error
	created   domain.Notification

	markReadBusinessID     int64
	markReadUserID         int64
	markReadNotificationID int64
	markAllBusinessID      int64
	markAllUserID          int64
}

func (m *mockRepo) Create(_ context.Context, notification domain.Notification) error {
	m.created = notification
	return m.createErr
}

func (m *mockRepo) EraseUserData(context.Context, int64) error { return nil }

func (m *mockRepo) List(_ context.Context, _, _ int64) ([]domain.Notification, error) {
	return m.list, nil
}

func (m *mockRepo) MarkRead(_ context.Context, businessID, userID, notificationID int64) error {
	m.markReadBusinessID = businessID
	m.markReadUserID = userID
	m.markReadNotificationID = notificationID
	return m.mrErr
}

func (m *mockRepo) MarkAllRead(_ context.Context, businessID, userID int64) error {
	m.markAllBusinessID = businessID
	m.markAllUserID = userID
	return m.maErr
}

func TestList_Delegates(t *testing.T) {
	s := &Service{repo: &mockRepo{list: []domain.Notification{{}}}}
	got, _ := s.List(context.Background(), 1, 1)
	if len(got) != 1 {
		t.Errorf("got %d", len(got))
	}
}

func TestCreate_ForwardsTenantAndRecipient(t *testing.T) {
	repo := &mockRepo{}
	s := &Service{repo: repo}
	want := domain.Notification{
		OwnerID: 10, BusinessID: 20, UserID: 30,
		Title: "Access request", Body: "Review", Type: "info", Link: "/team",
	}
	if err := s.Create(context.Background(), want); err != nil {
		t.Fatalf("Create: %v", err)
	}
	if repo.created != want {
		t.Errorf("Create forwarded %+v, want %+v", repo.created, want)
	}
}

func TestMarkRead_PropagatesError(t *testing.T) {
	want := errors.New("boom")
	s := &Service{repo: &mockRepo{mrErr: want}}
	if err := s.MarkRead(context.Background(), 1, 1, 5); !errors.Is(err, want) {
		t.Errorf("expected sentinel, got %v", err)
	}
}

func TestMarkAllRead_HappyPath(t *testing.T) {
	s := &Service{repo: &mockRepo{}}
	if err := s.MarkAllRead(context.Background(), 1, 1); err != nil {
		t.Errorf("unexpected: %v", err)
	}
}

// The tenant resolved by the handler has to reach the statement: without it
// the update matches the caller's rows in every business they belong to.
func TestMarkRead_ForwardsBusinessScope(t *testing.T) {
	repo := &mockRepo{}
	s := &Service{repo: repo}
	if err := s.MarkRead(context.Background(), 42, 7, 5); err != nil {
		t.Fatalf("MarkRead: %v", err)
	}
	if repo.markReadBusinessID != 42 || repo.markReadUserID != 7 || repo.markReadNotificationID != 5 {
		t.Errorf("MarkRead called with business=%d user=%d notification=%d, want 42/7/5",
			repo.markReadBusinessID, repo.markReadUserID, repo.markReadNotificationID)
	}
}

func TestMarkAllRead_ForwardsBusinessScope(t *testing.T) {
	repo := &mockRepo{}
	s := &Service{repo: repo}
	if err := s.MarkAllRead(context.Background(), 42, 7); err != nil {
		t.Fatalf("MarkAllRead: %v", err)
	}
	if repo.markAllBusinessID != 42 || repo.markAllUserID != 7 {
		t.Errorf("MarkAllRead called with business=%d user=%d, want 42/7",
			repo.markAllBusinessID, repo.markAllUserID)
	}
}

func TestListNamesEachActorOnce(t *testing.T) {
	var asked [][]int64
	s := &Service{
		repo: &mockRepo{list: []domain.Notification{{ID: 1, ActorID: 7}, {ID: 2, ActorID: 7}, {ID: 3}, {ID: 4, ActorID: 9}}},
		actorNames: func(_ context.Context, businessID int64, ids []int64) (map[int64]string, error) {
			if businessID != 41 {
				t.Errorf("names asked for business %d, want 41", businessID)
			}
			asked = append(asked, ids)
			return map[int64]string{7: "Rana Haddad"}, nil
		},
	}
	got, err := s.List(context.Background(), 41, 1)
	if err != nil {
		t.Fatalf("List: %v", err)
	}
	if len(asked) != 1 || len(asked[0]) != 2 {
		t.Fatalf("names asked %v, want one call for actors 7 and 9", asked)
	}
	if got[0].ActorName != "Rana Haddad" || got[1].ActorName != "Rana Haddad" {
		t.Errorf("actor 7 named %q and %q", got[0].ActorName, got[1].ActorName)
	}
	if got[2].ActorName != "" || got[3].ActorName != "" {
		t.Errorf("a system row or an unknown actor got a name: %q, %q", got[2].ActorName, got[3].ActorName)
	}
}

func TestListFailsWhenActorNamesFail(t *testing.T) {
	boom := errors.New("directory down")
	s := &Service{
		repo: &mockRepo{list: []domain.Notification{{ID: 1, ActorID: 7}}},
		actorNames: func(context.Context, int64, []int64) (map[int64]string, error) {
			return nil, boom
		},
	}
	if _, err := s.List(context.Background(), 42, 1); !errors.Is(err, boom) {
		t.Fatalf("err = %v, want the directory error", err)
	}
}

func TestResolveSubjectNeedsASubject(t *testing.T) {
	s := &Service{repo: &mockRepo{}}
	if err := s.ResolveSubject(context.Background(), domain.Resolution{BusinessID: 1, App: "flow", SubjectType: "task"}); err == nil {
		t.Fatal("want an error without a subject id")
	}
}

// Pages are cached under their filter; two filters sharing a key would show
// one list under the other's name.
func TestEveryFilterHasItsOwnCachedPage(t *testing.T) {
	seen := map[string]domain.ListFilter{}
	for _, filter := range []domain.ListFilter{
		{},
		{NeedsYou: true},
		{Done: true},
		{Unread: true},
		{NeedsYou: true, Unread: true},
		{Kind: "commented"},
		{App: "flow"},
		{App: "flow", NeedsYou: true},
	} {
		key := notificationsKey(1, 2, filter, 50, nil)
		if other, taken := seen[key]; taken {
			t.Errorf("%+v and %+v share the key %q", filter, other, key)
		}
		seen[key] = filter
	}
}
