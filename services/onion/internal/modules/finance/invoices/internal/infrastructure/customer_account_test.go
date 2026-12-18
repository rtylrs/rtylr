package infrastructure_test

import (
	"context"
	"fmt"
	"testing"
	"time"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/finance/invoices/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/currency"
	"github.com/voxire/onion/internal/testutil"
)

// TestCustomerAccount_OwesTheReceivables checks that a customer's charges less
// their payments come to what Finance's own receivables say, with an invoice
// in every status, part paid and not.
func TestCustomerAccount_OwesTheReceivables(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()
	const business int64 = 9200204
	const customer int64 = 932100001
	clean := func() {
		for _, q := range []string{`DELETE FROM finance_payments WHERE business_id = ?`, `DELETE FROM finance_invoices WHERE business_id = ?`} {
			if _, err := db.ExecContext(ctx, q, business); err != nil {
				t.Fatal(err)
			}
		}
	}
	clean()
	t.Cleanup(clean)
	for _, status := range []string{"draft", "sent", "viewed", "partial", "paid", "overdue", "cancelled", "void"} {
		for _, paid := range []string{"0.00", "40.00"} {
			if status == "draft" && paid != "0.00" {
				continue // A payment always takes an invoice out of draft.
			}
			res, err := db.ExecContext(ctx, `INSERT INTO finance_invoices (owner_id, business_id, invoice_number, client_name, customer_id, status, issue_date, due_date, currency, total, amount_paid, amount_due) VALUES (?, ?, ?, 'Client', ?, ?, '2026-11-01', '2026-11-30', 'USD', 100, ?, 100 - ?)`,
				business, business, fmt.Sprintf("ACC-%s-%s", status, paid), customer, status, paid, paid)
			if err != nil {
				t.Fatal(err)
			}
			if paid == "0.00" {
				continue
			}
			id, err := res.LastInsertId()
			if err != nil {
				t.Fatal(err)
			}
			if _, err := db.ExecContext(ctx, `INSERT INTO finance_payments (owner_id, business_id, invoice_id, amount, payment_date, method) VALUES (?, ?, ?, ?, '2026-11-02', 'cash')`, business, business, id, paid); err != nil {
				t.Fatal(err)
			}
		}
	}

	receivable, err := repo.SumTotalReceivable(ctx, business)
	if err != nil {
		t.Fatal(err)
	}
	want, err := currency.ParseAmount(fmt.Sprintf("%.2f", receivable))
	if err != nil {
		t.Fatal(err)
	}
	day := time.Date(2026, 12, 1, 0, 0, 0, 0, time.UTC)
	account, err := repo.CustomerAccount(ctx, business, customer, poscontract.CustomerAccountPeriod{From: day, To: day, Limit: 100})
	if err != nil {
		t.Fatal(err)
	}
	if len(account.Totals) != 1 {
		t.Fatalf("totals = %+v, want one currency", account.Totals)
	}
	got := account.Totals[0]
	read := func(v string) currency.Amount {
		a, err := currency.ParseAmount(v)
		if err != nil {
			t.Fatal(err)
		}
		return a
	}
	if owed := read(got.ChargedBefore) - read(got.PaidBefore); owed != want || read(got.DueNow) != want {
		t.Fatalf("charged less paid = %s and due = %s, want the %s Finance collects", owed, got.DueNow, want)
	}
}
