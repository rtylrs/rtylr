package infrastructure_test

import (
	"context"
	"fmt"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/pos/receipts/internal/domain"
	"github.com/voxire/onion/internal/modules/pos/receipts/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

func TestReceipts_CarryThePaymentOfTheOrder(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()
	paidAt := time.Date(2026, 12, 17, 10, 30, 0, 0, time.UTC)

	tests := []struct {
		status             domain.PaymentStatus
		orderStatus        string
		amountPaid, change float64
		paidAt             any
	}{
		{domain.PaymentStatusUnpaid, "pending", 0, 0, nil},
		{domain.PaymentStatusPartial, "pending", 25, 5, nil},
		{domain.PaymentStatusPaid, "paid", 60, 9.5, paidAt},
		{domain.PaymentStatusRefunded, "refunded", 50.5, 0, paidAt},
	}
	for i, tt := range tests {
		t.Run(string(tt.status), func(t *testing.T) {
			// payment_method is left out, as it is for an online menu order.
			res, err := db.ExecContext(ctx, `
				INSERT INTO pos_orders
					(owner_id, business_id, order_number, type, status, payment_status, amount_paid, change_due, total, paid_at)
				VALUES (?, ?, ?, 'online', ?, ?, ?, ?, 50.50, ?)`,
				testutil.OwnerID, testutil.OwnerID, fmt.Sprintf("RCPT-%d-%d", time.Now().UnixNano(), i),
				tt.orderStatus, string(tt.status), tt.amountPaid, tt.change, tt.paidAt)
			if err != nil {
				t.Fatalf("insert order: %v", err)
			}
			id, err := res.LastInsertId()
			if err != nil {
				t.Fatalf("order id: %v", err)
			}
			t.Cleanup(func() {
				if _, err := db.ExecContext(ctx, `DELETE FROM pos_orders WHERE id = ?`, id); err != nil {
					t.Errorf("delete order: %v", err)
				}
			})

			check := func(source string, got domain.Receipt) {
				t.Helper()
				if got.PaymentStatus != tt.status || got.AmountPaid != tt.amountPaid || got.ChangeDue != tt.change {
					t.Errorf("%s: got %s, %.2f paid, %.2f change", source, got.PaymentStatus, got.AmountPaid, got.ChangeDue)
				}
				if got.PaidAtRecorded != (tt.paidAt != nil) {
					t.Errorf("%s: PaidAtRecorded = %v", source, got.PaidAtRecorded)
				}
				if got.PaidAt.IsZero() {
					t.Errorf("%s: PaidAt is zero", source)
				}
			}

			receipt, err := repo.Get(ctx, testutil.OwnerID, id)
			if err != nil {
				t.Fatalf("Get: %v", err)
			}
			check("Get", *receipt)

			for _, dates := range [][2]string{{"", ""}, {"2020-01-01", ""}, {"", "2099-12-31"}, {"2020-01-01", "2099-12-31"}} {
				list, err := repo.List(ctx, testutil.OwnerID, dates[0], dates[1])
				if err != nil {
					t.Fatalf("List %v: %v", dates, err)
				}
				found := false
				for _, r := range list {
					if r.ID == id {
						found = true
						check(fmt.Sprintf("List %v", dates), r)
					}
				}
				if !found {
					t.Errorf("List %v does not return the order", dates)
				}
			}
		})
	}
}
