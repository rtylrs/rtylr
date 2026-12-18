package api

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"net/http"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/pos/orders/internal/domain"
	"github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/platform/tenant"
	"github.com/voxire/onion/internal/testutil"
	posorderspaymentsv1 "github.com/voxire/voxie/gen/go/pos/orders/payments/v1"
	posordersrefundsv1 "github.com/voxire/voxie/gen/go/pos/orders/refunds/v1"
	posordersv1 "github.com/voxire/voxie/gen/go/pos/orders/v1"
)

func posUserForBusiness(businessID, userID, locationID int64, isOwner bool, permissions ...string) *auth.AuthUser {
	var apps []authorization.EffectiveAppAccess
	if len(permissions) > 0 {
		scopes := make(map[string][]authorization.Scope, len(permissions))
		for _, perm := range permissions {
			scopes[perm] = []authorization.Scope{{Type: "pos_location", ID: fmt.Sprintf("%d", locationID)}}
		}
		apps = append(apps, authorization.EffectiveAppAccess{
			AppID:            authorization.AppPOS,
			Licensed:         true,
			HasAccess:        true,
			Permissions:      permissions,
			PermissionScopes: scopes,
		})
	}
	return &auth.AuthUser{
		BusinessID: businessID,
		UserID:     userID,
		EffectiveAccess: &authorization.EffectiveAccess{
			IsOwner: isOwner,
			Apps:    apps,
		},
	}
}

func assertOneKitError(t *testing.T, err error, wantStatus int, wantMsg string) {
	t.Helper()
	if err == nil {
		t.Fatalf("expected error status %d (%q), got nil", wantStatus, wantMsg)
	}
	var oneKitErr *onekiterrors.Error
	if !errors.As(err, &oneKitErr) {
		t.Fatalf("expected *onekiterrors.Error, got %T (%v)", err, err)
	}
	if int(oneKitErr.GetStatusCode()) != wantStatus {
		t.Fatalf("status = %d, want %d (msg=%q)", oneKitErr.GetStatusCode(), wantStatus, oneKitErr.Error())
	}
	if wantMsg != "" && oneKitErr.Error() != wantMsg {
		t.Fatalf("error message = %q, want %q", oneKitErr.Error(), wantMsg)
	}
}

func insertAPITestProduct(ctx context.Context, t *testing.T, db *sql.DB, businessID int64, name string, price float64) int64 {
	t.Helper()
	res, err := db.ExecContext(ctx, `
		INSERT INTO erp_products (owner_id, business_id, name, sku, sale_price, is_active)
		VALUES (?, ?, ?, ?, ?, TRUE)
	`, businessID, businessID, name, fmt.Sprintf("API-ISO-%d-%d", businessID, time.Now().UnixNano()), price)
	if err != nil {
		t.Fatalf("insert product for business %d: %v", businessID, err)
	}
	id, err := res.LastInsertId()
	if err != nil {
		t.Fatalf("product id: %v", err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, `DELETE FROM erp_products WHERE id = ?`, id)
	})
	return id
}

func readSessionTotalsRow(ctx context.Context, t *testing.T, db *sql.DB, sessionID int64) (sales, cash, refunds float64, orders int) {
	t.Helper()
	if err := db.QueryRowContext(ctx, `
		SELECT COALESCE(total_sales, 0), COALESCE(total_cash_sales, 0), COALESCE(total_refunds, 0), COALESCE(total_orders, 0)
		FROM pos_sessions WHERE id = ?`, sessionID).Scan(&sales, &cash, &refunds, &orders); err != nil {
		t.Fatalf("read session %d totals: %v", sessionID, err)
	}
	return sales, cash, refunds, orders
}

type sessionIsolationScopeResolver struct{}

func (sessionIsolationScopeResolver) UserBusiness(_ context.Context, businessID, _ int64) (int64, error) {
	return businessID, nil
}

func (sessionIsolationScopeResolver) BusinessOwner(_ context.Context, businessID int64) (int64, error) {
	return businessID, nil
}

func (sessionIsolationScopeResolver) ActiveBusinessOwner(_ context.Context, businessID int64) (int64, error) {
	return businessID, nil
}

func TestPOSOrderSessionIsolation_TwoBusinesses(t *testing.T) {
	db := testutil.OpenDB(t)
	t.Cleanup(tenant.SetScopeResolver(sessionIsolationScopeResolver{}))
	ctx := context.Background()
	svc := newOrderTestService(ctx, db)
	orderAPI := NewOrderAPI(svc)
	paymentAPI := NewPaymentAPI(svc)
	refundAPI := NewRefundAPI(svc)
	compatCreate := &CreateOrderCompatHandler{Service: svc}

	const (
		businessA int64 = testutil.OwnerID
		businessB int64 = 991109
		staffA    int64 = 4195
		staffB    int64 = 994195
		locA      int64 = 3001
	)

	locB, err := svc.CreateLocation(ctx, businessB, domain.LocationInput{Name: "TenantBBranch"})
	if err != nil {
		t.Fatalf("create location B: %v", err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, `DELETE FROM pos_locations WHERE id = ?`, locB)
	})

	productA := insertAPITestProduct(ctx, t, db, businessA, "TenantAItem", 15.00)
	productB := insertAPITestProduct(ctx, t, db, businessB, "TenantBItem", 25.00)

	sessionA, err := svc.OpenSession(ctx, businessA, staffA, domain.OpenSessionInput{LocationID: locA, OpeningCash: 50.00})
	if err != nil {
		t.Fatalf("open session A: %v", err)
	}
	sessionB, err := svc.OpenSession(ctx, businessB, staffB, domain.OpenSessionInput{LocationID: locB, OpeningCash: 100.00})
	if err != nil {
		t.Fatalf("open session B: %v", err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, `DELETE FROM pos_refunds WHERE business_id IN (?, ?) AND order_id IN (SELECT id FROM pos_orders WHERE session_id IN (?, ?))`, businessA, businessB, sessionA, sessionB)
		_, _ = db.ExecContext(ctx, `DELETE FROM pos_order_items WHERE order_id IN (SELECT id FROM pos_orders WHERE session_id IN (?, ?))`, sessionA, sessionB)
		_, _ = db.ExecContext(ctx, `DELETE FROM pos_orders WHERE session_id IN (?, ?)`, sessionA, sessionB)
		_, _ = db.ExecContext(ctx, `DELETE FROM pos_sessions WHERE id IN (?, ?)`, sessionA, sessionB)
	})

	ctxOwnerA := auth.WithAuthUser(ctx, posUserForBusiness(businessA, staffA, locA, true, "pos:orders:create", "pos:orders:view", "pos:orders:refund"))
	ctxMemberPOSA := auth.WithAuthUser(ctx, posUserForBusiness(businessA, staffA+2, locA, false, "pos:orders:create", "pos:orders:view"))
	ctxMemberNoPOS := auth.WithAuthUser(ctx, posUserForBusiness(businessA, staffA+1, locA, false))
	ctxOwnerB := auth.WithAuthUser(ctx, posUserForBusiness(businessB, staffB, locB, true, "pos:orders:create", "pos:orders:view", "pos:orders:refund"))

	// Business B creates and pays one order ($25 cash) and leaves a second order unpaid.
	bPaidRes, err := orderAPI.CreateOrder(ctxOwnerB, &posordersv1.CreateOrderRequest{
		SessionId: sessionB,
		Type:      "takeaway",
		Items:     []*posordersv1.CreateOrderItemInput{{MenuItemId: productB, Name: "TenantBItem", Quantity: 1}},
	})
	if err != nil {
		t.Fatalf("business B create paid order: %v", err)
	}
	if _, err := paymentAPI.ProcessPayment(ctxOwnerB, &posorderspaymentsv1.ProcessPaymentRequest{
		OrderId:       bPaidRes.OrderId,
		PaymentMethod: "cash",
		AmountPaid:    testutil.Float64Ptr(25.00),
	}); err != nil {
		t.Fatalf("business B pay order: %v", err)
	}
	bUnpaidRes, err := orderAPI.CreateOrder(ctxOwnerB, &posordersv1.CreateOrderRequest{
		SessionId: sessionB,
		Type:      "takeaway",
		Items:     []*posordersv1.CreateOrderItemInput{{MenuItemId: productB, Name: "TenantBItem", Quantity: 1}},
	})
	if err != nil {
		t.Fatalf("business B create unpaid order: %v", err)
	}

	// Verify baseline totals for B.
	salesB, cashB, refundsB, ordersB := readSessionTotalsRow(ctx, t, db, sessionB)
	if salesB != 25.00 || cashB != 25.00 || refundsB != 0.00 || ordersB != 1 {
		t.Fatalf("baseline B totals = (%.2f, %.2f, %.2f, %d), want (25, 25, 0, 1)", salesB, cashB, refundsB, ordersB)
	}

	// Member without POS role is refused with 403.
	_, err = orderAPI.CreateOrder(ctxMemberNoPOS, &posordersv1.CreateOrderRequest{
		SessionId: sessionA,
		Type:      "takeaway",
		Items:     []*posordersv1.CreateOrderItemInput{{MenuItemId: productA, Name: "TenantAItem", Quantity: 1}},
	})
	assertOneKitError(t, err, http.StatusForbidden, "")

	// 1. Business A creating an order with Business B's session_id is refused with 404
	// using the exact same wording as a nonexistent session id.
	_, foreignErr := orderAPI.CreateOrder(ctxOwnerA, &posordersv1.CreateOrderRequest{
		SessionId: sessionB,
		Type:      "takeaway",
		Items:     []*posordersv1.CreateOrderItemInput{{MenuItemId: productA, Name: "TenantAItem", Quantity: 1}},
	})
	assertOneKitError(t, foreignErr, http.StatusNotFound, "Session not found")

	_, missingErr := orderAPI.CreateOrder(ctxOwnerA, &posordersv1.CreateOrderRequest{
		SessionId: 99999999,
		Type:      "takeaway",
		Items:     []*posordersv1.CreateOrderItemInput{{MenuItemId: productA, Name: "TenantAItem", Quantity: 1}},
	})
	assertOneKitError(t, missingErr, http.StatusNotFound, "Session not found")

	// Member with POS role in A is also refused when passing B's session_id.
	_, memberForeignErr := orderAPI.CreateOrder(ctxMemberPOSA, &posordersv1.CreateOrderRequest{
		SessionId: sessionB,
		Type:      "takeaway",
		Items:     []*posordersv1.CreateOrderItemInput{{MenuItemId: productA, Name: "TenantAItem", Quantity: 1}},
	})
	assertOneKitError(t, memberForeignErr, http.StatusNotFound, "Session not found")

	// Compat create in A with B's session_id is also refused.
	_, compatErr := compatCreate.Serve(ctxOwnerA, &CreateOrderCompatRequest{
		SessionID: sessionB,
		Type:      "takeaway",
		Items:     []OrderCompatItemInput{{MenuItemID: productA, Name: "TenantAItem", Quantity: 1}},
	})
	assertOneKitError(t, compatErr, http.StatusBadRequest, "The register session is not open for this cashier")

	// 2. Business A paying Business B's order (linked to B's session) is refused with 404.
	_, payErr := paymentAPI.ProcessPayment(ctxOwnerA, &posorderspaymentsv1.ProcessPaymentRequest{
		OrderId:       bUnpaidRes.OrderId,
		PaymentMethod: "cash",
		AmountPaid:    testutil.Float64Ptr(25.00),
	})
	assertOneKitError(t, payErr, http.StatusNotFound, "Order not found")

	// 3. Business A refunding Business B's paid order (linked to B's session) is refused with 404.
	refundAmt := 10.00
	_, refErr := refundAPI.ProcessRefund(ctxOwnerA, &posordersrefundsv1.ProcessRefundRequest{
		OrderId: bPaidRes.OrderId,
		Amount:  &refundAmt,
		Reason:  "cross-tenant attempt",
	})
	assertOneKitError(t, refErr, http.StatusNotFound, "Order not found")

	// 4. Defence in depth: even if a legacy pre-fix row in Business A already carries B's session_id,
	// paying and refunding that order in A must never mutate Business B's session totals.
	legacyRes, err := db.ExecContext(ctx, `
		INSERT INTO pos_orders (owner_id, business_id, session_id, order_number, type, status, payment_status, subtotal, tax_amount, total, staff_id)
		VALUES (?, ?, ?, ?, 'takeaway', 'pending', 'unpaid', 15.00, 0.00, 15.00, ?)
	`, businessA, businessA, sessionB, fmt.Sprintf("LEGACY-ISO-%d", time.Now().UnixNano()), staffA)
	if err != nil {
		t.Fatalf("insert legacy row: %v", err)
	}
	legacyOrderID, _ := legacyRes.LastInsertId()

	if _, err := paymentAPI.ProcessPayment(ctxOwnerA, &posorderspaymentsv1.ProcessPaymentRequest{
		OrderId:       legacyOrderID,
		PaymentMethod: "cash",
		AmountPaid:    testutil.Float64Ptr(15.00),
	}); err != nil {
		t.Fatalf("pay legacy order in A: %v", err)
	}
	legacyRefund := 5.00
	if _, err := refundAPI.ProcessRefund(ctxOwnerA, &posordersrefundsv1.ProcessRefundRequest{
		OrderId: legacyOrderID,
		Amount:  &legacyRefund,
		Reason:  "legacy refund",
	}); err != nil {
		t.Fatalf("refund legacy order in A: %v", err)
	}

	// Business B's totals must still be completely untouched.
	salesB, cashB, refundsB, ordersB = readSessionTotalsRow(ctx, t, db, sessionB)
	if salesB != 25.00 || cashB != 25.00 || refundsB != 0.00 || ordersB != 1 {
		t.Fatalf("business B totals changed after A actions: (%.2f, %.2f, %.2f, %d), want (25, 25, 0, 1)",
			salesB, cashB, refundsB, ordersB)
	}

	// 5. Same-business flow in Business A still updates Business A's own session totals accurately.
	aRes, err := orderAPI.CreateOrder(ctxOwnerA, &posordersv1.CreateOrderRequest{
		SessionId: sessionA,
		Type:      "takeaway",
		Items:     []*posordersv1.CreateOrderItemInput{{MenuItemId: productA, Name: "TenantAItem", Quantity: 1}},
	})
	if err != nil {
		t.Fatalf("business A create own order: %v", err)
	}
	if _, err := paymentAPI.ProcessPayment(ctxOwnerA, &posorderspaymentsv1.ProcessPaymentRequest{
		OrderId:       aRes.OrderId,
		PaymentMethod: "cash",
		AmountPaid:    testutil.Float64Ptr(15.00),
	}); err != nil {
		t.Fatalf("business A pay own order: %v", err)
	}
	aRefund := 3.00
	if _, err := refundAPI.ProcessRefund(ctxOwnerA, &posordersrefundsv1.ProcessRefundRequest{
		OrderId: aRes.OrderId,
		Amount:  &aRefund,
		Reason:  "own refund",
	}); err != nil {
		t.Fatalf("business A refund own order: %v", err)
	}

	// A refund is paid out of the refunder's open session. staffA paid out both
	// A refunds from session A: the 3.00 here and the 5.00 on the legacy order
	// in step 4, whose session_id points at Business B. That 5.00 never reaches
	// Business B, which is what the checks above and below prove.
	salesA, cashA, refundsA, ordersA := readSessionTotalsRow(ctx, t, db, sessionA)
	if salesA != 15.00 || cashA != 15.00 || refundsA != 8.00 || ordersA != 1 {
		t.Fatalf("business A totals = (%.2f, %.2f, %.2f, %d), want (15, 15, 8, 1)", salesA, cashA, refundsA, ordersA)
	}
	salesB, cashB, refundsB, ordersB = readSessionTotalsRow(ctx, t, db, sessionB)
	if salesB != 25.00 || cashB != 25.00 || refundsB != 0.00 || ordersB != 1 {
		t.Fatalf("business B totals changed after A own-session flow: (%.2f, %.2f, %.2f, %d), want (25, 25, 0, 1)",
			salesB, cashB, refundsB, ordersB)
	}
}
