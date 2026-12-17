package application

import (
	"context"
	"testing"

	"github.com/voxire/onion/internal/modules/erp/purchase_orders/internal/domain"
	"github.com/voxire/onion/internal/platform/cache/cacher"
)

// listCacheRepo keeps orders per business, newest first, as the database does.
type listCacheRepo struct {
	repository
	orders map[int64][]domain.PurchaseOrder
	lists  int
}

func (r *listCacheRepo) ListPurchaseOrders(_ context.Context, businessID int64, status string, limit, offset int32) ([]domain.PurchaseOrder, error) {
	r.lists++
	rows := []domain.PurchaseOrder{}
	for _, order := range r.orders[businessID] {
		if status == "" || string(order.Status) == status {
			rows = append(rows, order)
		}
	}
	start := min(int(offset), len(rows))
	return rows[start:min(start+int(limit), len(rows))], nil
}

func (r *listCacheRepo) CreatePurchaseOrder(_ context.Context, businessID int64, input domain.PurchaseOrderInput, createdBy int64) (int64, error) {
	id := int64(len(r.orders[businessID]) + 1)
	order := domain.PurchaseOrder{ID: id, BusinessID: businessID, PONumber: input.PONumber, Status: domain.POStatusDraft, CreatedBy: createdBy}
	r.orders[businessID] = append([]domain.PurchaseOrder{order}, r.orders[businessID]...)
	return id, nil
}

func (r *listCacheRepo) setStatus(businessID, id int64, status string) {
	for i := range r.orders[businessID] {
		if r.orders[businessID][i].ID == id {
			r.orders[businessID][i].Status = domain.PurchaseOrderStatus(status)
		}
	}
}

func (r *listCacheRepo) UpdatePurchaseOrderStatus(_ context.Context, businessID, id int64, status string) error {
	r.setStatus(businessID, id, status)
	return nil
}

func (r *listCacheRepo) ApprovePurchaseOrder(_ context.Context, businessID, id int64) error {
	r.setStatus(businessID, id, string(domain.POStatusApproved))
	return nil
}

func (r *listCacheRepo) ReceivePurchaseOrder(_ context.Context, businessID, id, _, _ int64, _ []domain.PurchaseOrderItem) error {
	r.setStatus(businessID, id, string(domain.POStatusReceived))
	return nil
}

func (r *listCacheRepo) GetByID(_ context.Context, businessID, id int64) (domain.PurchaseOrder, error) {
	for _, order := range r.orders[businessID] {
		if order.ID == id {
			return order, nil
		}
	}
	return domain.PurchaseOrder{}, domain.ErrPurchaseOrderNotFound
}

func newListCacheService(t *testing.T) (context.Context, *Service, *listCacheRepo) {
	t.Helper()
	ctx := context.Background()
	if err := cacher.InitializeLocalCache(ctx); err != nil {
		t.Fatalf("InitializeLocalCache: %v", err)
	}
	repo := &listCacheRepo{orders: map[int64][]domain.PurchaseOrder{}}
	return ctx, NewService(repo), repo
}

func listOrders(ctx context.Context, t *testing.T, service *Service, businessID int64, status string) []domain.PurchaseOrder {
	t.Helper()
	orders, _, err := service.ListPurchaseOrders(ctx, businessID, status, 1, 50)
	if err != nil {
		t.Fatalf("ListPurchaseOrders: %v", err)
	}
	return orders
}

func createOrder(ctx context.Context, t *testing.T, service *Service, businessID int64, number string) int64 {
	t.Helper()
	id, err := service.CreatePurchaseOrder(ctx, businessID, domain.PurchaseOrderInput{
		SupplierID: 1,
		PONumber:   number,
		Items:      []domain.PurchaseOrderItemInput{{ProductID: 1, QuantityOrdered: 1, UnitCost: 1}},
	}, 7)
	if err != nil {
		t.Fatalf("CreatePurchaseOrder: %v", err)
	}
	return id
}

func TestNewPurchaseOrderIsInTheListAtOnce(t *testing.T) {
	const businessID, otherBusinessID = int64(1), int64(11)
	ctx, service, repo := newListCacheService(t)
	createOrder(ctx, t, service, businessID, "PO-1")
	createOrder(ctx, t, service, otherBusinessID, "OTHER-1")
	for _, status := range []string{"", "draft"} {
		if got := len(listOrders(ctx, t, service, businessID, status)); got != 1 {
			t.Fatalf("status %q: %d orders before the second one, want 1", status, got)
		}
	}
	listOrders(ctx, t, service, otherBusinessID, "")

	createOrder(ctx, t, service, businessID, "PO-2")

	for _, status := range []string{"", "draft"} {
		orders := listOrders(ctx, t, service, businessID, status)
		if len(orders) != 2 || orders[0].PONumber != "PO-2" {
			t.Errorf("status %q: list right after the create = %+v, want PO-2 first of 2", status, orders)
		}
	}

	listsBefore := repo.lists
	if got := len(listOrders(ctx, t, service, otherBusinessID, "")); got != 1 {
		t.Errorf("the other business sees %d orders, want its own 1", got)
	}
	if repo.lists != listsBefore {
		t.Error("creating an order for one business cleared the list of another")
	}
}

func TestPurchaseOrderStatusChangeIsInTheListAtOnce(t *testing.T) {
	const businessID = int64(1)
	for _, tc := range []struct {
		name   string
		change func(ctx context.Context, service *Service, id int64) error
		want   domain.PurchaseOrderStatus
	}{
		{"sent", func(ctx context.Context, service *Service, id int64) error {
			return service.UpdatePurchaseOrderStatus(ctx, businessID, id, string(domain.POStatusSent))
		}, domain.POStatusSent},
		{"approved", func(ctx context.Context, service *Service, id int64) error {
			return service.ApprovePurchaseOrder(ctx, businessID, id, 8)
		}, domain.POStatusApproved},
		{"received", func(ctx context.Context, service *Service, id int64) error {
			return service.ReceivePurchaseOrder(ctx, businessID, id, 8, 0, nil)
		}, domain.POStatusReceived},
	} {
		t.Run(tc.name, func(t *testing.T) {
			ctx, service, _ := newListCacheService(t)
			id := createOrder(ctx, t, service, businessID, "PO-1")
			listOrders(ctx, t, service, businessID, "")
			listOrders(ctx, t, service, businessID, "draft")

			if err := tc.change(ctx, service, id); err != nil {
				t.Fatalf("change status: %v", err)
			}

			if orders := listOrders(ctx, t, service, businessID, ""); len(orders) != 1 || orders[0].Status != tc.want {
				t.Errorf("list right after the change = %+v, want status %q", orders, tc.want)
			}
			if orders := listOrders(ctx, t, service, businessID, "draft"); len(orders) != 0 {
				t.Errorf("the order is still listed as a draft: %+v", orders)
			}
		})
	}
}
