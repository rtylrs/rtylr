package application

import (
	"context"
	"encoding/json"
	"errors"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/pos/audit/internal/domain"
	"github.com/voxire/onion/internal/platform/cursor"
	"github.com/voxire/onion/internal/platform/poshistory"
)

type mockRepo struct {
	list      []domain.AuditLog
	createID  int64
	listErr   error
	createErr error
	created   int
	lineErr   error
}

type pagedMockRepo struct {
	mockRepo
	filter domain.AuditLogFilter
}

func (m *pagedMockRepo) List(_ context.Context, filter domain.AuditLogFilter) ([]domain.AuditLog, error) {
	m.filter = filter
	return m.list, m.listErr
}

func (m *mockRepo) List(_ context.Context, _ domain.AuditLogFilter) ([]domain.AuditLog, error) {
	return m.list, m.listErr
}

func (m *mockRepo) Create(_ context.Context, _ domain.AuditLogInput) (int64, error) {
	m.created++
	return m.createID, m.createErr
}

func (m *mockRepo) HistoryAfter(_ context.Context, _ int64, _ string) (json.RawMessage, bool, error) {
	return nil, false, nil
}

func (m *mockRepo) HistoryLineID(_ context.Context, _ int64, _ string) (int64, bool, error) {
	return 0, false, m.lineErr
}

func (m *mockRepo) PlacesInBusiness(_ context.Context, _, _ int64, _ *int64) (bool, error) {
	return true, nil
}

func TestList_Delegates(t *testing.T) {
	s := &Service{repo: &mockRepo{list: []domain.AuditLog{{}}}}
	got, _ := s.List(context.Background(), domain.AuditLogFilter{})
	if len(got) != 1 {
		t.Errorf("got %d", len(got))
	}
}

func TestRecord_PropagatesError(t *testing.T) {
	want := errors.New("boom")
	s := &Service{repo: &mockRepo{createErr: want}}
	event := poshistory.Event{BusinessID: 1, BranchID: 2, EmployeeID: 3, Action: "a", EntityType: "e", Key: "k"}
	if err := s.Record(context.Background(), event); !errors.Is(err, want) {
		t.Errorf("expected sentinel, got %v", err)
	}
}

func TestRecord_RefusesAnIncompleteEvent(t *testing.T) {
	repo := &mockRepo{}
	s := &Service{repo: repo}
	full := poshistory.Event{BusinessID: 1, BranchID: 2, EmployeeID: 3, Action: "a", EntityType: "e", Key: "k"}
	for name, change := range map[string]func(*poshistory.Event){
		"no business": func(e *poshistory.Event) { e.BusinessID = 0 },
		"no branch":   func(e *poshistory.Event) { e.BranchID = 0 },
		"no employee": func(e *poshistory.Event) { e.EmployeeID = 0 },
		"no action":   func(e *poshistory.Event) { e.Action = " " },
		"no entity":   func(e *poshistory.Event) { e.EntityType = "" },
		"no key":      func(e *poshistory.Event) { e.Key = "" },
	} {
		event := full
		change(&event)
		if err := s.Record(context.Background(), event); !errors.Is(err, poshistory.ErrInvalidEvent) {
			t.Errorf("%s: error = %v, want ErrInvalidEvent", name, err)
		}
	}
	if repo.created != 0 {
		t.Fatalf("%d incomplete events were written", repo.created)
	}
}

func TestListPageCapsLimitAndProvidesContinuation(t *testing.T) {
	logs := make([]domain.AuditLog, 51)
	for i := range logs {
		logs[i] = domain.AuditLog{ID: int64(100 - i), CreatedAt: time.Date(2026, 8, 13, 12, 0, i, 0, time.UTC)}
	}
	repo := &pagedMockRepo{mockRepo: mockRepo{list: logs}}
	s := &Service{repo: repo}

	page, err := s.ListPage(context.Background(), domain.AuditLogFilter{BusinessID: 1, Limit: 50})
	if err != nil {
		t.Fatal(err)
	}
	if len(page.Logs) != 50 {
		t.Fatalf("logs = %d, want 50", len(page.Logs))
	}
	if page.NextCursor == "" {
		t.Fatal("next cursor is empty")
	}
	boundary, err := cursor.DecodeCreatedAtID(page.NextCursor)
	if err != nil {
		t.Fatal(err)
	}
	if boundary.ID != logs[49].ID {
		t.Fatalf("cursor id = %d, want final returned id %d", boundary.ID, logs[49].ID)
	}
	if repo.filter.Limit != 51 {
		t.Fatalf("query limit = %d, want 51", repo.filter.Limit)
	}
}

// A link that cannot be looked up never costs the line itself.
func TestRecord_KeepsTheLineWhenItsLinkCannotBeRead(t *testing.T) {
	repo := &mockRepo{lineErr: errors.New("the database is away")}
	err := (&Service{repo: repo}).Record(context.Background(), poshistory.Event{
		BusinessID: 1, BranchID: 2, EmployeeID: 3, Action: "a", EntityType: "b", Key: "k", CorrectsKey: "before",
	})
	if err != nil || repo.created != 1 {
		t.Fatalf("%d lines, %v", repo.created, err)
	}
}
