package application

import (
	"context"
	"errors"
	"testing"

	"github.com/voxire/onion/internal/modules/pos/kds/internal/domain"
)

type mockRepo struct {
	orders  []domain.KDSOrder
	listErr error
	upErr   error
	upIDErr error
}

func (m *mockRepo) ListActiveOrders(_ context.Context, _ int64) ([]domain.KDSOrder, error) {
	return m.orders, m.listErr
}

func (m *mockRepo) UpdateItemStatus(_ context.Context, _ domain.UpdateItemStatusInput) (int64, error) {
	return 0, m.upErr
}

func (m *mockRepo) UpdateItemStatusByItemID(_ context.Context, _, _ int64, _ string) (int64, error) {
	return 0, m.upIDErr
}

func TestListActiveOrdersByStation_NoStationReturnsAll(t *testing.T) {
	m := &mockRepo{orders: []domain.KDSOrder{{KitchenNotes: "grill"}, {KitchenNotes: "fryer"}}}
	s := &Service{repo: m}
	got, _ := s.ListActiveOrdersByStation(context.Background(), 1, "")
	if len(got) != 2 {
		t.Errorf("expected 2, got %d", len(got))
	}
}

func TestListActiveOrdersByStation_FiltersByStation(t *testing.T) {
	m := &mockRepo{orders: []domain.KDSOrder{
		{KitchenNotes: "Grill order"},
		{KitchenNotes: "Salad bar"},
		{KitchenNotes: "GRILL extra"},
	}}
	s := &Service{repo: m}
	got, _ := s.ListActiveOrdersByStation(context.Background(), 1, "grill")
	if len(got) != 2 {
		t.Errorf("expected 2 grill orders (case-insensitive), got %d", len(got))
	}
}

func TestListActiveOrdersByStation_PropagatesError(t *testing.T) {
	want := errors.New("boom")
	s := &Service{repo: &mockRepo{listErr: want}}
	if _, err := s.ListActiveOrdersByStation(context.Background(), 1, "grill"); !errors.Is(err, want) {
		t.Errorf("expected sentinel, got %v", err)
	}
}

func TestUpdateItemStatus_HappyPath(t *testing.T) {
	s := &Service{repo: &mockRepo{}}
	if err := s.UpdateItemStatus(context.Background(), domain.UpdateItemStatusInput{}); err != nil {
		t.Errorf("unexpected: %v", err)
	}
	if err := s.UpdateItemStatusByItemID(context.Background(), 1, 5, "ready"); err != nil {
		t.Errorf("unexpected: %v", err)
	}
}

type orderRepo struct {
	mockRepo
	orderID int64
}

func (r *orderRepo) UpdateItemStatus(context.Context, domain.UpdateItemStatusInput) (int64, error) {
	return r.orderID, r.upErr
}

func (r *orderRepo) UpdateItemStatusByItemID(context.Context, int64, int64, string) (int64, error) {
	return r.orderID, r.upIDErr
}

func TestKitchenChangesTellTheObserverWhichOrderMoved(t *testing.T) {
	repo := &orderRepo{orderID: 55}
	var seen []int64
	s := (&Service{repo: repo}).WithOrderObserver(func(_ context.Context, businessID, orderID int64) {
		if businessID != 3 {
			t.Errorf("business = %d, want 3", businessID)
		}
		seen = append(seen, orderID)
	})
	if err := s.UpdateItemStatus(context.Background(), domain.UpdateItemStatusInput{BusinessID: 3, ItemID: 1, Status: "ready"}); err != nil {
		t.Fatal(err)
	}
	if err := s.UpdateItemStatusByItemID(context.Background(), 3, 1, "ready"); err != nil {
		t.Fatal(err)
	}
	repo.upErr = errors.New("db down")
	_ = s.UpdateItemStatus(context.Background(), domain.UpdateItemStatusInput{BusinessID: 3, ItemID: 1, Status: "ready"})
	if len(seen) != 2 || seen[0] != 55 || seen[1] != 55 {
		t.Fatalf("observer saw %v, want order 55 twice and nothing for the failure", seen)
	}
}
