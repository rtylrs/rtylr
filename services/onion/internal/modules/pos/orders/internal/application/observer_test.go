package application

import (
	"context"
	"errors"
	"testing"

	"github.com/voxire/onion/internal/modules/pos/orders/internal/domain"
)

type statusRepo struct {
	fakePublicOrderRepo
	failStatus bool
}

func (r *statusRepo) UpdateOrderStatus(context.Context, int64, int64, domain.OrderStatus) error {
	if r.failStatus {
		return errors.New("db down")
	}
	return nil
}

func (r *statusRepo) VoidOrder(context.Context, int64, int64, string) error { return nil }

func (r *statusRepo) GetOrder(context.Context, int64, int64) (*domain.Order, error) {
	return &domain.Order{Status: domain.OrderStatusPending}, nil
}

type observed struct{ businessID, orderID int64 }

func TestStatusChangesTellTheObserverOnlyOnceStored(t *testing.T) {
	repo := &statusRepo{}
	var seen []observed
	svc := NewService(repo, nil).WithOrderObserver(func(_ context.Context, businessID, orderID int64) {
		seen = append(seen, observed{businessID, orderID})
	})
	ctx := context.Background()

	if err := svc.UpdateOrderStatus(ctx, 7, 70, domain.OrderStatusReady); err != nil {
		t.Fatal(err)
	}
	if err := svc.VoidOrder(ctx, 7, 71, "mistake", ""); err != nil {
		t.Fatal(err)
	}
	if err := svc.SendToKitchen(ctx, 7, 72); err != nil {
		t.Fatal(err)
	}
	want := []observed{{7, 70}, {7, 71}, {7, 72}}
	if len(seen) != len(want) {
		t.Fatalf("observer saw %v, want %v", seen, want)
	}
	for i := range want {
		if seen[i] != want[i] {
			t.Fatalf("observer saw %v, want %v", seen, want)
		}
	}

	// A refused or failed change tells nobody.
	seen = nil
	if err := svc.UpdateOrderStatus(ctx, 7, 70, domain.OrderStatusPaid); !errors.Is(err, domain.ErrOrderStatusRequiresWorkflow) {
		t.Fatalf("paid by status = %v", err)
	}
	repo.failStatus = true
	if err := svc.UpdateOrderStatus(ctx, 7, 70, domain.OrderStatusReady); err == nil {
		t.Fatal("a failed write succeeded")
	}
	if len(seen) != 0 {
		t.Fatalf("observer heard of changes that never happened: %v", seen)
	}
}

func TestMenuCheckoutReturnsTheTicketItsPageFollows(t *testing.T) {
	repo := &fakePublicOrderRepo{basePrice: 3}
	var asked string
	svc := NewService(repo, nil).WithPublicOrderPager(func(_ context.Context, businessID, orderID int64, mode string) string {
		asked = mode
		return "pager-token"
	})
	got, err := svc.CreatePublicOrder(context.Background(), 42, PublicOrderInput{
		FulfillmentMode: "self_service",
		Items:           []PublicOrderItemInput{{MenuItemID: 1, Quantity: 1}},
	})
	if err != nil {
		t.Fatal(err)
	}
	if got.PagerToken != "pager-token" || asked != "self_service" || got.PublicToken == "" {
		t.Fatalf("checkout = %+v (asked for %q)", got, asked)
	}
}
