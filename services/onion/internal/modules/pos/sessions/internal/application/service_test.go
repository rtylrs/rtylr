package application

import (
	"context"
	"encoding/json"
	"errors"
	"testing"

	"github.com/voxire/onion/internal/modules/pos/sessions/internal/domain"
	"github.com/voxire/onion/internal/platform/currency"
	"github.com/voxire/onion/internal/platform/poshistory"
)

type mockRepo struct {
	list     []domain.Session
	sess     *domain.Session
	openID   int64
	listErr  error
	getErr   error
	openErr  error
	closeErr error
	cash     domain.SessionCash
	closed   domain.CloseSessionInput
	stored   []domain.CloseCount
}

func (m *mockRepo) CloseCounts(context.Context, int64, int64, int64) ([]domain.CloseCount, error) {
	return m.stored, nil
}

type nopHistory struct{ lines []poshistory.Event }

func (h *nopHistory) Record(_ context.Context, event poshistory.Event) error {
	h.lines = append(h.lines, event)
	return event.Validate()
}

func (h *nopHistory) After(context.Context, int64, string) (json.RawMessage, bool, error) {
	return nil, false, nil
}

func (m *mockRepo) List(_ context.Context, _ int64) ([]domain.Session, error) {
	return m.list, m.listErr
}

func (m *mockRepo) Get(_ context.Context, _, _ int64) (*domain.Session, error) {
	return m.sess, m.getErr
}

func (m *mockRepo) Open(_ context.Context, _ domain.OpenSessionInput) (int64, error) {
	return m.openID, m.openErr
}

func (m *mockRepo) Close(_ context.Context, input domain.CloseSessionInput) error {
	m.closed = input
	return m.closeErr
}

func (m *mockRepo) SessionCash(context.Context, int64, int64) (domain.SessionCash, error) {
	return m.cash, nil
}

func TestList_Delegates(t *testing.T) {
	s := &Service{repo: &mockRepo{list: []domain.Session{{}}}}
	got, _ := s.List(context.Background(), 1)
	if len(got) != 1 {
		t.Errorf("got %d", len(got))
	}
}

func TestOpen_ValidationRejectsEmptyInput(t *testing.T) {
	s := &Service{repo: &mockRepo{}}
	if _, err := s.Open(context.Background(), domain.OpenSessionInput{}); err == nil {
		t.Error("expected validation error for empty input")
	}
}

func TestOpen_PropagatesError(t *testing.T) {
	want := errors.New("boom")
	s := &Service{repo: &mockRepo{openErr: want}}
	validInput := domain.OpenSessionInput{OwnerID: 1}
	if _, err := s.Open(context.Background(), validInput); !errors.Is(err, want) {
		t.Errorf("expected sentinel, got %v", err)
	}
}

func TestClose_ValidationRejectsEmptyInput(t *testing.T) {
	s := &Service{repo: &mockRepo{}}
	if _, err := s.Close(context.Background(), domain.CloseSessionInput{}); err == nil {
		t.Error("expected validation error for empty input")
	}
}

func TestClose_PropagatesError(t *testing.T) {
	want := errors.New("boom")
	s := &Service{repo: &mockRepo{closeErr: want}, history: &nopHistory{}}
	validInput := domain.CloseSessionInput{ID: 1, OwnerID: 1}
	if _, err := s.Close(context.Background(), validInput); !errors.Is(err, want) {
		t.Errorf("expected sentinel, got %v", err)
	}
}

func TestGet_HappyPath(t *testing.T) {
	want := &domain.Session{ID: 7}
	s := &Service{repo: &mockRepo{sess: want}}
	got, _ := s.Get(context.Background(), 1, 7)
	if got != want {
		t.Errorf("got %+v", got)
	}
}

// Close stores the same expected figure the session cash read returns, so the
// recorded variance is the one the cashier saw.
func TestClose_StoresTheSessionExpectedCash(t *testing.T) {
	location := int64(3)
	repo := &mockRepo{
		cash: domain.SessionCash{Currency: "USD", OpeningFloat: 10000, CashSales: 2500, CashRefunds: 500},
		sess: &domain.Session{ID: 7, LocationID: &location},
	}
	s := &Service{repo: repo, history: &nopHistory{}}
	if _, err := s.Close(context.Background(), domain.CloseSessionInput{ID: 7, OwnerID: 1, BusinessID: 1, ClosingFloat: 120}); err != nil {
		t.Fatalf("Close: %v", err)
	}
	if got := repo.closed.ExpectedCash.String(); got != "120.00" {
		t.Fatalf("stored expected cash = %s, want 120.00", got)
	}
}

// A staff caller reads only the session they opened, as with closing.
func TestCash_RefusesAnotherStaffMembersSession(t *testing.T) {
	owner := int64(5)
	s := &Service{repo: &mockRepo{sess: &domain.Session{ID: 7, StaffID: &owner}}}
	if _, err := s.Cash(context.Background(), 1, 6, 7); err != domain.ErrSessionNotFound {
		t.Fatalf("Cash for another staff member's session: err = %v, want ErrSessionNotFound", err)
	}
	if _, err := s.Cash(context.Background(), 1, 5, 7); err != nil {
		t.Fatalf("Cash for own session: %v", err)
	}
}

// A close records one History line per currency, keyed by the session and the
// currency, and a retried close that the server already stored returns the
// counts first stored.
func TestClose_ReplayReturnsTheStoredCounts(t *testing.T) {
	location := int64(3)
	counted := currency.Amount(5000)
	stored := []domain.CloseCount{{Currency: "USD", MinorUnits: 2, Expected: 5000, Counted: &counted}}
	history := &nopHistory{}
	repo := &mockRepo{
		cash:     domain.SessionCash{Currency: "USD", OpeningFloat: 500},
		sess:     &domain.Session{ID: 7, LocationID: &location},
		closeErr: domain.ErrSessionNotFound,
		stored:   stored,
	}
	s := &Service{repo: repo, history: history}
	got, err := s.Close(context.Background(), domain.CloseSessionInput{ID: 7, OwnerID: 1, BusinessID: 1, StaffID: 1, ClosingFloat: 99})
	if err != nil {
		t.Fatalf("Close: %v", err)
	}
	if len(got) != 1 || got[0].Counted == nil || *got[0].Counted != counted {
		t.Fatalf("replay returned %+v, want the stored counts", got)
	}
	if len(history.lines) != 1 || history.lines[0].Key != "session.close.counted:7:USD" {
		t.Fatalf("history lines = %+v", history.lines)
	}
}

// A close of a session the caller cannot see, with nothing stored, stays not
// found.
func TestClose_NotFoundWithNothingStored(t *testing.T) {
	repo := &mockRepo{cash: domain.SessionCash{Currency: "USD"}, closeErr: domain.ErrSessionNotFound}
	s := &Service{repo: repo, history: &nopHistory{}}
	if _, err := s.Close(context.Background(), domain.CloseSessionInput{ID: 7, OwnerID: 1, BusinessID: 1, ClosingFloat: 1}); !errors.Is(err, domain.ErrSessionNotFound) {
		t.Fatalf("err = %v, want not found", err)
	}
}
