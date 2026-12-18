package infrastructure_test

import (
	"context"
	"database/sql"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/finance/finance_reports/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

// seedDinarLedger posts sales of 1.235 and then 0.001 dinars into a safe, the way
// the journal now keeps them. Rounding each line to two places would report
// 1.24; the ledger holds 1.236.
func seedDinarLedger(t *testing.T, db *sql.DB, business int64) {
	t.Helper()
	exec := func(query string, args ...any) sql.Result {
		t.Helper()
		res, err := db.Exec(query, args...)
		if err != nil {
			t.Fatalf("%s: %v", query, err)
		}
		return res
	}
	t.Cleanup(func() {
		_, _ = db.Exec(`DELETE l FROM finance_journal_lines l JOIN finance_journal_entries e ON e.id = l.entry_id WHERE e.business_id = ?`, business)
		_, _ = db.Exec(`DELETE FROM finance_journal_entries WHERE business_id = ?`, business)
		_, _ = db.Exec(`DELETE FROM finance_accounts WHERE business_id = ?`, business)
	})
	cash, _ := exec(`INSERT INTO finance_accounts (owner_id, business_id, name, code, type, currency, balance, is_active)
		VALUES (?, ?, 'Safe', '1060-1', 'asset', 'KWD', 0, TRUE)`, business, business).LastInsertId()
	sales, _ := exec(`INSERT INTO finance_accounts (owner_id, business_id, name, code, type, currency, balance, is_active)
		VALUES (?, ?, 'Sales', '4000', 'revenue', 'KWD', 0, TRUE)`, business, business).LastInsertId()
	for _, amount := range []string{"1.235", "0.001"} {
		entry, _ := exec(`INSERT INTO finance_journal_entries (owner_id, business_id, date, description, status, posted_at)
			VALUES (?, ?, '2026-12-14', 'dinars', 'posted', CURRENT_TIMESTAMP)`, business, business).LastInsertId()
		exec(`INSERT INTO finance_journal_lines (entry_id, account_id, debit, credit) VALUES (?, ?, ?, '0'), (?, ?, '0', ?)`,
			entry, cash, amount, entry, sales, amount)
	}
}

func TestReportsReadTheJournalsThirdDecimalPlace(t *testing.T) {
	db := testutil.OpenDB(t)
	business := 991_600_000 + time.Now().UnixNano()%100_000
	seedDinarLedger(t, db, business)
	repo := infrastructure.NewRepository(db).WithReportingCurrency(func(context.Context, int64) (string, error) { return "KWD", nil })
	ctx := context.Background()

	assets, err := repo.SumAccountsByType(ctx, business, "asset")
	if err != nil || assets != 1.236 {
		t.Fatalf("assets %v (%v), want 1.236", assets, err)
	}
	lines, err := repo.ListBalanceSheetAccounts(ctx, business, time.Date(2026, 12, 31, 0, 0, 0, 0, time.UTC))
	if err != nil {
		t.Fatal(err)
	}
	amounts := map[string]float64{}
	for _, l := range lines {
		amounts[l.Code] = l.Amount
	}
	if amounts["1060-1"] != 1.236 {
		t.Fatalf("balance sheet %v, want the safe at 1.236", amounts)
	}
	income, err := repo.SumPostedNetIncome(ctx, business)
	if err != nil || income != 1.236 {
		t.Fatalf("net income %v (%v), want 1.236", income, err)
	}
	incomeAsOf, err := repo.SumPostedNetIncomeAsOf(ctx, business, time.Date(2026, 12, 31, 0, 0, 0, 0, time.UTC))
	if err != nil || incomeAsOf != 1.236 {
		t.Fatalf("net income as of the 31st %v (%v), want 1.236", incomeAsOf, err)
	}
}
