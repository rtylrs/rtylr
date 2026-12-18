package infrastructure_test

import (
	"context"
	"database/sql"
	"fmt"
	"testing"

	"github.com/voxire/onion/internal/modules/pos/daysummary/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

// A day of its own, far from the rows other tests write today.
const refundDay = "2019-03-07"

// Rows planted for this test only, removed when it ends.
var refundDayOrderIDs = []int64{919030701, 919030702, 919030703}

// plantRefundDay writes one day's trading: a $100 sale refunded in full, a
// $50 sale with a $10 part refund and a $30 sale with no refund, all cash.
// Refunding in full retires the order (payment_status = 'refunded', as
// MarkOrderRefunded writes it); a part refund leaves it 'paid'.
func plantRefundDay(t *testing.T, db *sql.DB) {
	t.Helper()
	ctx := context.Background()
	removeRefundDay(t, db)
	t.Cleanup(func() { removeRefundDay(t, db) })

	orders := []struct {
		id            int64
		total         float64
		status        string
		paymentStatus string
	}{
		{refundDayOrderIDs[0], 100, "refunded", "refunded"},
		{refundDayOrderIDs[1], 50, "paid", "paid"},
		{refundDayOrderIDs[2], 30, "paid", "paid"},
	}
	for _, o := range orders {
		if _, err := db.ExecContext(ctx, `
			INSERT INTO pos_orders
			    (id, owner_id, business_id, order_number, status, payment_status, payment_method, subtotal, total, paid_at)
			VALUES (?, ?, ?, ?, ?, ?, 'cash', ?, ?, '2019-03-07 12:00:00')`,
			o.id, testutil.OwnerID, testutil.BusinessID, fmt.Sprintf("RD-%d", o.id), o.status, o.paymentStatus, o.total, o.total,
		); err != nil {
			t.Fatalf("plant order %d: %v", o.id, err)
		}
	}

	refunds := []struct {
		orderID int64
		amount  float64
	}{
		{refundDayOrderIDs[0], 100},
		{refundDayOrderIDs[1], 10},
	}
	for _, r := range refunds {
		if _, err := db.ExecContext(ctx, `
			INSERT INTO pos_refunds (owner_id, business_id, order_id, amount, refunded_at)
			VALUES (?, ?, ?, ?, '2019-03-07 15:00:00')`,
			testutil.OwnerID, testutil.BusinessID, r.orderID, r.amount,
		); err != nil {
			t.Fatalf("plant refund for order %d: %v", r.orderID, err)
		}
	}
}

func removeRefundDay(t *testing.T, db *sql.DB) {
	t.Helper()
	ctx := context.Background()
	for _, id := range refundDayOrderIDs {
		if _, err := db.ExecContext(ctx, `DELETE FROM pos_refunds WHERE business_id = ? AND order_id = ?`, testutil.BusinessID, id); err != nil {
			t.Fatalf("remove refunds for order %d: %v", id, err)
		}
		if _, err := db.ExecContext(ctx, `DELETE FROM pos_orders WHERE business_id = ? AND id = ?`, testutil.BusinessID, id); err != nil {
			t.Fatalf("remove order %d: %v", id, err)
		}
	}
}

// Net sales is gross sales less refunds. A refund in full must come off once:
// the sale stays in the day's gross and the refund comes off it, rather than
// the sale vanishing from gross and the refund coming off again.
func TestGetDaySummary_FullRefundComesOffNetSalesOnce(t *testing.T) {
	db := testutil.OpenDB(t)
	plantRefundDay(t, db)

	summary, err := infrastructure.NewRepository(db).GetDaySummary(context.Background(), testutil.BusinessID, refundDay)
	if err != nil {
		t.Fatalf("GetDaySummary: %v", err)
	}

	if summary.TotalSales != 180 {
		t.Errorf("gross sales = %g, want 180 (every sale paid that day, refunded or not)", summary.TotalSales)
	}
	if summary.TotalOrders != 3 {
		t.Errorf("orders = %d, want 3", summary.TotalOrders)
	}
	if summary.TotalRefunds != 110 {
		t.Errorf("refunds = %g, want 110", summary.TotalRefunds)
	}
	if got := summary.NetRevenue(); got != 70 {
		t.Errorf("net sales = %g, want 70 (180 sold less 110 refunded)", got)
	}
	if got := summary.CashSales(); got != 180 {
		t.Errorf("cash sales = %g, want 180, the same orders as gross sales", got)
	}
}
