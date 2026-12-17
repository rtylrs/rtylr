package infrastructure_test

import (
	"context"
	"reflect"
	"testing"

	"github.com/voxire/onion/internal/modules/pos/kds/internal/domain"
	"github.com/voxire/onion/internal/modules/pos/kds/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

func TestKDS_ListActiveOrders_NoError(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)

	orders, err := repo.ListActiveOrders(context.Background(), testutil.OwnerID)
	if err != nil {
		t.Fatalf("ListActiveOrders: %v", err)
	}
	_ = orders
}

func TestKDS_ListActiveOrders_ReturnsNonNilSlice(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)

	orders, err := repo.ListActiveOrders(context.Background(), testutil.OwnerID)
	if err != nil {
		t.Fatalf("ListActiveOrders: %v", err)
	}
	if orders == nil {
		t.Fatal("expected non-nil slice, got nil")
	}
}

func TestKDS_ListActiveOrders_WrongOwnerReturnsEmpty(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)

	orders, err := repo.ListActiveOrders(context.Background(), 999999)
	if err != nil {
		t.Fatalf("ListActiveOrders wrong owner: %v", err)
	}
	if len(orders) != 0 {
		t.Fatalf("expected 0 orders for unknown owner, got %d", len(orders))
	}
}

func TestKDS_ListActiveOrders_OrdersHaveNonZeroID(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)

	orders, err := repo.ListActiveOrders(context.Background(), testutil.OwnerID)
	if err != nil {
		t.Fatalf("ListActiveOrders: %v", err)
	}
	for i, o := range orders {
		if o.ID == 0 {
			t.Errorf("order[%d].ID is zero", i)
		}
	}
}

func TestKDS_ListActiveOrders_OrdersHaveNonEmptyStatus(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)

	orders, err := repo.ListActiveOrders(context.Background(), testutil.OwnerID)
	if err != nil {
		t.Fatalf("ListActiveOrders: %v", err)
	}
	for i, o := range orders {
		if o.Status == "" {
			t.Errorf("order[%d].Status is empty", i)
		}
	}
}

func TestKDS_ListActiveOrders_OrdersHaveNonEmptyOrderNumber(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)

	orders, err := repo.ListActiveOrders(context.Background(), testutil.OwnerID)
	if err != nil {
		t.Fatalf("ListActiveOrders: %v", err)
	}
	for i, o := range orders {
		if o.OrderNumber == "" {
			t.Errorf("order[%d].OrderNumber is empty", i)
		}
	}
}

func TestKDS_ListActiveOrders_ItemsSliceNonNil(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)

	orders, err := repo.ListActiveOrders(context.Background(), testutil.OwnerID)
	if err != nil {
		t.Fatalf("ListActiveOrders: %v", err)
	}
	for i, o := range orders {
		if o.Items == nil {
			t.Errorf("order[%d].Items is nil", i)
		}
	}
}

func TestKDS_ListActiveOrders_EachItemLinkedToOrder(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)

	orders, err := repo.ListActiveOrders(context.Background(), testutil.OwnerID)
	if err != nil {
		t.Fatalf("ListActiveOrders: %v", err)
	}
	for i, o := range orders {
		for j, item := range o.Items {
			if item.OrderID != o.ID {
				t.Errorf("order[%d].Items[%d].OrderID = %d, want %d", i, j, item.OrderID, o.ID)
			}
		}
	}
}

func TestKDS_ListActiveOrders_StatusOnlyActiveValues(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)

	validStatuses := map[string]bool{"confirmed": true, "preparing": true, "ready": true}

	orders, err := repo.ListActiveOrders(context.Background(), testutil.OwnerID)
	if err != nil {
		t.Fatalf("ListActiveOrders: %v", err)
	}
	for i, o := range orders {
		if !validStatuses[o.Status] {
			t.Errorf("order[%d].Status = %q, want one of confirmed/preparing/ready", i, o.Status)
		}
	}
}

func TestKDS_ListActiveOrders_EachItemHasNonEmptyName(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)

	orders, err := repo.ListActiveOrders(context.Background(), testutil.OwnerID)
	if err != nil {
		t.Fatalf("ListActiveOrders: %v", err)
	}
	for i, o := range orders {
		for j, item := range o.Items {
			if item.Name == "" {
				t.Errorf("order[%d].Items[%d].Name is empty", i, j)
			}
		}
	}
}

func TestKDS_UpdateItemStatus_NonExistentIsCallable(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)

	// Non-existent IDs -- should not panic; no rows affected is acceptable.
	_, err := repo.UpdateItemStatus(context.Background(), domain.UpdateItemStatusInput{
		OwnerID: testutil.OwnerID,
		OrderID: 9999999,
		ItemID:  9999999,
		Status:  "ready",
	})
	_ = err
}

func TestKDS_UpdateItemStatusByItemID_NonExistentIsCallable(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)

	_, err := repo.UpdateItemStatusByItemID(context.Background(), testutil.OwnerID, 9999999, "ready")
	_ = err
}

func TestKDS_ListActiveOrders_EachItemHasPositiveOrZeroQuantity(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)

	orders, err := repo.ListActiveOrders(context.Background(), testutil.OwnerID)
	if err != nil {
		t.Fatalf("ListActiveOrders: %v", err)
	}
	for i, o := range orders {
		for j, item := range o.Items {
			if item.Quantity < 0 {
				t.Errorf("order[%d].Items[%d].Quantity = %f, want >= 0", i, j, item.Quantity)
			}
		}
	}
}

func TestKDS_ListActiveOrders_CarriesOrderAndItemNotes(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	const businessID int64 = 981_406_217
	testutil.EnsureBusiness(t, db, businessID, testutil.OwnerID)
	t.Cleanup(func() {
		_, _ = db.Exec(`DELETE oi FROM pos_order_items oi JOIN pos_orders o ON o.id = oi.order_id WHERE o.business_id = ?`, businessID)
		_, _ = db.Exec(`DELETE FROM pos_orders WHERE business_id = ?`, businessID)
		_, _ = db.Exec(`DELETE FROM businesses WHERE id = ?`, businessID)
	})

	insert := func(number string, notes, itemNotes any) {
		t.Helper()
		res, err := db.Exec(`INSERT INTO pos_orders (owner_id, business_id, order_number, type, status, subtotal, total, notes)
			VALUES (?, ?, ?, 'takeaway', 'confirmed', 5, 5, ?)`, businessID, businessID, number, notes)
		if err != nil {
			t.Fatalf("insert order %s: %v", number, err)
		}
		orderID, err := res.LastInsertId()
		if err != nil {
			t.Fatalf("order id for %s: %v", number, err)
		}
		if _, err := db.Exec(`INSERT INTO pos_order_items (order_id, name, quantity, unit_price, total, notes)
			VALUES (?, 'Burger', 1, 5, 5, ?)`, orderID, itemNotes); err != nil {
			t.Fatalf("insert item for %s: %v", number, err)
		}
	}
	insert("KDS-NOTE-1", "بدون بصل\nDisplay currency: USD", "no pickles")
	insert("KDS-NOTE-2", nil, nil)

	orders, err := repo.ListActiveOrders(context.Background(), businessID)
	if err != nil {
		t.Fatalf("ListActiveOrders: %v", err)
	}
	got := map[string][2]string{}
	for _, o := range orders {
		if len(o.Items) != 1 {
			t.Fatalf("order %s has %d items, want 1", o.OrderNumber, len(o.Items))
		}
		got[o.OrderNumber] = [2]string{o.Notes, o.Items[0].Notes}
	}
	want := map[string][2]string{
		"KDS-NOTE-1": {"بدون بصل\nDisplay currency: USD", "no pickles"},
		"KDS-NOTE-2": {"", ""},
	}
	if !reflect.DeepEqual(got, want) {
		t.Fatalf("notes = %v, want %v", got, want)
	}
}
