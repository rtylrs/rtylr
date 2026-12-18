package api

import (
	"context"
	"database/sql"
	"fmt"
	"net/http"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/crm/customers"
	"github.com/voxire/onion/internal/modules/pos/orders/internal/application"
	"github.com/voxire/onion/internal/modules/pos/orders/internal/domain"
	"github.com/voxire/onion/internal/modules/pos/orders/internal/infrastructure"
	"github.com/voxire/onion/internal/modules/pos/settings"
	"github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/testutil"
	posordersv1 "github.com/voxire/voxie/gen/go/pos/orders/v1"
)

func insertAPITestCustomer(ctx context.Context, t *testing.T, db *sql.DB, businessID int64, firstName string) int64 {
	t.Helper()
	res, err := db.ExecContext(ctx,
		`INSERT INTO crm_customers (owner_id, business_id, first_name, last_name, email) VALUES (?, ?, ?, 'Test', ?)`,
		businessID, businessID, firstName, fmt.Sprintf("%s-%d@example.test", firstName, time.Now().UnixNano()))
	if err != nil {
		t.Fatalf("insert test customer: %v", err)
	}
	id, err := res.LastInsertId()
	if err != nil {
		t.Fatalf("test customer id: %v", err)
	}
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM crm_customers WHERE id = ?`, id) })
	return id
}

func TestPOSOrders_TwoBusinesses_RejectsForeignLocationAndCustomerIDs(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.WithoutCancel(context.Background())

	customersMod := customers.NewModule(ctx, db)
	repo := infrastructure.NewRepository(db).
		WithSalesProductReader(func(readCtx context.Context, businessID, productID int64) (string, string, string, string, error) {
			var name, sku, price, tax string
			err := db.QueryRowContext(readCtx,
				`SELECT name, COALESCE(sku, ''), COALESCE(CAST(sale_price AS CHAR), '0'), COALESCE(CAST(tax_rate AS CHAR), '0')
				 FROM erp_products WHERE business_id = ? AND id = ?`,
				businessID, productID,
			).Scan(&name, &sku, &price, &tax)
			return name, sku, price, tax, err
		}).
		WithCustomerExistsReader(customersMod.CustomerExists)
	svc := application.NewService(repo, settings.NewService(ctx, db))
	orderAPI := NewOrderAPI(svc)
	compatCreate := &CreateOrderCompatHandler{Service: svc}
	resumeHandler := &ResumeOrderHandler{Service: svc}

	const (
		businessA int64 = testutil.OwnerID
		businessB int64 = 991203
		locA      int64 = 3001
	)
	suffix := time.Now().UnixNano()

	staffARes, err := db.ExecContext(ctx,
		`INSERT INTO users (full_name, email, password_hash, business_id) VALUES (?, ?, 'hash', ?)`,
		"Order Staff A", fmt.Sprintf("order-staff-a-%d@example.test", suffix), businessA)
	if err != nil {
		t.Fatalf("insert staff A: %v", err)
	}
	staffA, _ := staffARes.LastInsertId()
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM users WHERE id = ?`, staffA) })
	if _, err := db.ExecContext(ctx,
		`INSERT INTO authorization_business_members (business_id, user_id, member_type, status) VALUES (?, ?, 'member', 'active')`,
		businessA, staffA); err != nil {
		t.Fatalf("insert membership staff A: %v", err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, `DELETE FROM authorization_business_members WHERE business_id = ? AND user_id = ?`, businessA, staffA)
	})

	locB, err := svc.CreateLocation(ctx, businessB, domain.LocationInput{Name: "OrderTenantBBranch"})
	if err != nil {
		t.Fatalf("create location B: %v", err)
	}
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM pos_locations WHERE id = ?`, locB) })

	customerA := insertAPITestCustomer(ctx, t, db, businessA, "CustA")
	customerB := insertAPITestCustomer(ctx, t, db, businessB, "CustB")
	productA := insertAPITestProduct(ctx, t, db, businessA, "OrderIDCheckItem", 10.00)

	sessionA, err := svc.OpenSession(ctx, businessA, staffA, domain.OpenSessionInput{LocationID: locA, OpeningCash: 50})
	if err != nil {
		t.Fatalf("open session A: %v", err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, `DELETE FROM pos_order_items WHERE order_id IN (SELECT id FROM pos_orders WHERE session_id = ?)`, sessionA)
		_, _ = db.ExecContext(ctx, `DELETE FROM pos_orders WHERE session_id = ?`, sessionA)
		_, _ = db.ExecContext(ctx, `DELETE FROM pos_sessions WHERE id = ?`, sessionA)
	})

	ctxA := auth.WithAuthUser(ctx, posUserForBusiness(businessA, staffA, locA, true, "pos:orders:create", "pos:orders:view"))

	// 1. POST /pos/orders/v1/orders rejects Business B's location_id and customer_id with 404.
	_, err = orderAPI.CreateOrder(ctxA, &posordersv1.CreateOrderRequest{
		SessionId:  sessionA,
		LocationId: locB,
		Type:       "takeaway",
		Items:      []*posordersv1.CreateOrderItemInput{{MenuItemId: productA, Name: "OrderIDCheckItem", Quantity: 1}},
	})
	assertOneKitError(t, err, http.StatusNotFound, "Location not found")

	_, err = orderAPI.CreateOrder(ctxA, &posordersv1.CreateOrderRequest{
		SessionId:  sessionA,
		LocationId: locA,
		CustomerId: customerB,
		Type:       "takeaway",
		Items:      []*posordersv1.CreateOrderItemInput{{MenuItemId: productA, Name: "OrderIDCheckItem", Quantity: 1}},
	})
	assertOneKitError(t, err, http.StatusNotFound, "Customer not found")

	// Nonexistent customer returns identical 404 wording (no cross-tenant oracle).
	nonexistentID := int64(999999991)
	_, err = orderAPI.CreateOrder(ctxA, &posordersv1.CreateOrderRequest{
		SessionId:  sessionA,
		LocationId: locA,
		CustomerId: nonexistentID,
		Type:       "takeaway",
		Items:      []*posordersv1.CreateOrderItemInput{{MenuItemId: productA, Name: "OrderIDCheckItem", Quantity: 1}},
	})
	assertOneKitError(t, err, http.StatusNotFound, "Customer not found")

	// 2. POST /pos/orders/compat rejects Business B's location_id and customer_id with 404.
	_, err = compatCreate.Serve(ctxA, &CreateOrderCompatRequest{
		SessionID:  sessionA,
		LocationID: locB,
		Type:       "takeaway",
		Items:      []OrderCompatItemInput{{MenuItemID: productA, Quantity: 1}},
	})
	assertOneKitError(t, err, http.StatusNotFound, "Location not found")

	_, err = compatCreate.Serve(ctxA, &CreateOrderCompatRequest{
		SessionID:  sessionA,
		LocationID: locA,
		CustomerID: customerB,
		Type:       "takeaway",
		Items:      []OrderCompatItemInput{{MenuItemID: productA, Quantity: 1}},
	})
	assertOneKitError(t, err, http.StatusNotFound, "Customer not found")

	// 3. Valid same-business order succeeds on compat route.
	created, err := compatCreate.Serve(ctxA, &CreateOrderCompatRequest{
		SessionID:  sessionA,
		LocationID: locA,
		CustomerID: customerA,
		Type:       "takeaway",
		Items:      []OrderCompatItemInput{{MenuItemID: productA, Quantity: 1}},
	})
	if err != nil {
		t.Fatalf("same-business compat order create failed: %v", err)
	}

	// 4. PUT /pos/orders/{id}/resume rejects Business B's customer_id and location_id without modifying order.
	_, err = resumeHandler.Serve(ctxA, &ResumeOrderRequest{
		OrderID:    created.OrderID,
		LocationID: locA,
		CustomerID: customerB,
		Type:       "takeaway",
		Items:      []OrderCompatItemInput{{MenuItemID: productA, Quantity: 2}},
	})
	assertOneKitError(t, err, http.StatusNotFound, "Customer not found")

	_, err = resumeHandler.Serve(ctxA, &ResumeOrderRequest{
		OrderID:    created.OrderID,
		LocationID: locB,
		CustomerID: customerA,
		Type:       "takeaway",
		Items:      []OrderCompatItemInput{{MenuItemID: productA, Quantity: 2}},
	})
	assertOneKitError(t, err, http.StatusNotFound, "Location not found")

	// Verify the order still references customerA and original quantity 1.
	afterOrder, err := svc.GetOrder(ctx, businessA, created.OrderID)
	if err != nil {
		t.Fatalf("GetOrder: %v", err)
	}
	if afterOrder.CustomerID != customerA {
		t.Fatalf("order customer_id = %d, want %d", afterOrder.CustomerID, customerA)
	}
	if len(afterOrder.Items) != 1 || afterOrder.Items[0].Quantity != 1 {
		t.Fatalf("expected original order items untouched, got %+v", afterOrder.Items)
	}

	// 5. Same-business resume succeeds.
	if _, err := resumeHandler.Serve(ctxA, &ResumeOrderRequest{
		OrderID:    created.OrderID,
		LocationID: locA,
		CustomerID: customerA,
		Type:       "takeaway",
		Items:      []OrderCompatItemInput{{MenuItemID: productA, Quantity: 2}},
	}); err != nil {
		t.Fatalf("same-business resume failed: %v", err)
	}
}
