package api

import (
	"context"
	"testing"
	"time"

	"github.com/voxire/onion/internal/testutil"
)

// An expense from the till with no rate has no value in the business's
// currency, so adding its amount would call lira dollars. It stays out of the
// waiting sum and in the count. One entered in Finance is added as before.
func TestAnExpenseWithNoValueIsCountedAndNotAddedToWhatIsWaiting(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	const lebanon, kuwait = int64(987654531), int64(987654532)
	cleanup := func() {
		for _, business := range []int64{lebanon, kuwait} {
			_, _ = db.Exec(`DELETE FROM finance_expenses WHERE business_id = ?`, business)
			_, _ = db.Exec(`DELETE FROM businesses WHERE id = ?`, business)
		}
	}
	cleanup()
	t.Cleanup(cleanup)
	exec := func(query string, args ...any) {
		t.Helper()
		if _, err := db.Exec(query, args...); err != nil {
			t.Fatalf("%s: %v", query, err)
		}
	}
	for business, currency := range map[int64]string{lebanon: "USD", kuwait: "KWD"} {
		exec(`INSERT INTO businesses (id, name, owner_id, currency, is_active) VALUES (?, ?, ?, ?, TRUE)`, business, "Pending Test "+currency, business, currency)
	}
	now := time.Now().UTC()
	day := time.Date(now.Year(), now.Month(), 1, 0, 0, 0, 0, time.UTC).Format("2006-01-02")
	add := func(business int64, amount, currency, paidIn string, entry any) {
		t.Helper()
		var source, original any
		if entry != nil {
			source = "pos_register_entry"
		}
		if paidIn != "" {
			original = paidIn
		}
		exec(`INSERT INTO finance_expenses (owner_id, business_id, description, amount, currency, expense_date, status, source_type, source_id, original_currency) VALUES (1, ?, 'x', ?, ?, ?, 'pending', ?, ?, ?)`,
			business, amount, currency, day, source, entry, original)
	}
	add(lebanon, "1000000", "LBP", "LBP", 1)
	add(lebanon, "12.500", "USD", "LBP", 2)
	add(lebanon, "30", "EUR", "", nil)
	add(kuwait, "4.125", "KWD", "", 1)
	add(kuwait, "9", "USD", "USD", 2)

	service := newInvoicesServiceForTest(db)
	for business, want := range map[int64]struct {
		sum   float64
		count int64
	}{lebanon: {42.5, 3}, kuwait: {4.125, 2}} {
		pl, err := service.GetPLReport(ctx, business, "month", day)
		if err != nil {
			t.Fatal(err)
		}
		dash, err := service.GetDashboard(ctx, business)
		if err != nil {
			t.Fatal(err)
		}
		if pl.PendingExpenses != want.sum || int64(pl.PendingExpenseCount) != want.count {
			t.Errorf("business %d: the P&L has %v over %d waiting, want %v over %d", business, pl.PendingExpenses, pl.PendingExpenseCount, want.sum, want.count)
		}
		if dash.PendingExpenses != want.sum || int64(dash.PendingExpenseCount) != want.count {
			t.Errorf("business %d: the dashboard has %v over %d waiting, want %v over %d", business, dash.PendingExpenses, dash.PendingExpenseCount, want.sum, want.count)
		}
	}
}
