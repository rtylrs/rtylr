package infrastructure_test

import (
	"context"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/finance/finance_reconciliation/internal/domain"
	"github.com/voxire/onion/internal/modules/finance/finance_reconciliation/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

// An expense paid from the drawer never went through the bank, so it is not
// offered to match a bank line and cannot be matched by its id.
func TestAnExpenseFromTheTillIsNeverMatchedToTheBank(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	repo := infrastructure.NewRepository(db)
	business := int64(994_000_000) + time.Now().UnixNano()%1_000_000
	t.Cleanup(func() {
		for _, table := range []string{"finance_reconciliation_matches", "finance_bank_feeds", "finance_bank_accounts", "finance_expenses"} {
			_, _ = db.Exec("DELETE FROM "+table+" WHERE business_id = ?", business)
		}
	})
	add := func(query string, args ...any) int64 {
		t.Helper()
		res, err := db.Exec(query, args...)
		if err != nil {
			t.Fatalf("%s: %v", query, err)
		}
		id, _ := res.LastInsertId()
		return id
	}
	typed := add(`INSERT INTO finance_expenses (owner_id, business_id, description, amount, currency, expense_date, status) VALUES (1, ?, 'Rent', 40, 'USD', '2026-12-01', 'approved')`, business)
	till := add(`INSERT INTO finance_expenses (owner_id, business_id, description, amount, currency, expense_date, status, source_type, source_id, review_status)
		VALUES (1, ?, 'Ice', 40, 'USD', '2026-12-01', 'approved', 'pos_register_entry', 9, 'pending')`, business)
	account := add(`INSERT INTO finance_bank_accounts (owner_id, business_id, name) VALUES (1, ?, 'Main')`, business)
	feed := add(`INSERT INTO finance_bank_feeds (owner_id, business_id, bank_account_id, amount_minor_units, currency, occurred_at, description, external_id) VALUES (1, ?, ?, -4000, 'USD', '2026-12-01', 'Out', 'till-1')`, business, account)

	items, err := repo.ListUnmatchedExpenses(ctx, business)
	if err != nil {
		t.Fatal(err)
	}
	if len(items) != 1 || items[0].ID != typed {
		t.Errorf("offered %+v, want the expense entered in Finance alone", items)
	}
	match := domain.MatchInput{BankFeedID: feed, TargetType: domain.TargetTypeExpense, TargetID: till}
	if ok, err := repo.TargetExists(ctx, business, match); err != nil || ok {
		t.Errorf("a till expense is a match target: %v, %v", ok, err)
	}
	if id, err := repo.CreateMatch(ctx, business, match); err == nil {
		t.Errorf("a till expense was matched as %d", id)
	}
	match.TargetID = typed
	if _, err := repo.CreateMatch(ctx, business, match); err != nil {
		t.Errorf("an expense entered in Finance: %v", err)
	}
}
