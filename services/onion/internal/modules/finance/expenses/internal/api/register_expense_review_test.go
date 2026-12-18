package api

import (
	"context"
	"database/sql"
	"errors"
	"net/http"
	"slices"
	"testing"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/testutil"
	financeexpensesv1 "github.com/voxire/voxie/gen/go/finance/expenses/v1"
)

// reviewAPI is a manager of the test business who may also approve expenses.
func reviewAPI(t *testing.T, db *sql.DB) (*ExpensesAPI, context.Context) {
	t.Helper()
	api, ctx := expenseCategoriesAPI(t, db)
	user, ok := authPkg.GetAuthUser(ctx)
	if !ok {
		t.Fatal("no user in the test context")
	}
	app := &user.EffectiveAccess.Apps[0]
	app.Permissions = append(slices.Clone(app.Permissions), "finance:expenses:approve")
	return api, ctx
}

// tillExpense records a Register entry of 1,000,000 LBP and returns its
// expense. baseAmount is empty when no rate was known.
func tillExpense(ctx context.Context, t *testing.T, api *ExpensesAPI, entryID int64, baseAmount string) *financeexpensesv1.Expense {
	t.Helper()
	entry := poscontract.RecordedRegisterEntry{
		Type: poscontract.RegisterEntryExpense, OccurredOn: "2026-12-15", Amount: "1000000", Currency: "LBP", Description: "Taxi",
	}
	if baseAmount != "" {
		entry.BaseAmount, entry.BaseCurrency, entry.ExchangeRate = baseAmount, "USD", "89500"
	}
	if err := api.Service.RecordRegisterExpense(ctx, expenseCategoriesBusinessID, entryID, entry); err != nil {
		t.Fatal(err)
	}
	return storedExpense(ctx, t, api, entryID)
}

func storedExpense(ctx context.Context, t *testing.T, api *ExpensesAPI, entryID int64) *financeexpensesv1.Expense {
	t.Helper()
	list, err := api.ListExpenses(ctx, &financeexpensesv1.ListExpensesRequest{})
	if err != nil {
		t.Fatal(err)
	}
	for _, expense := range list.GetExpenses() {
		if expense.GetSourceId() == entryID {
			return expense
		}
	}
	t.Fatalf("no expense for entry %d", entryID)
	return nil
}

func review(ctx context.Context, api *ExpensesAPI, id int64, status string) error {
	_, err := api.UpdateExpenseStatus(ctx, &financeexpensesv1.UpdateExpenseStatusRequest{Id: id, Body: &financeexpensesv1.UpdateExpenseStatusBody{Status: status}})
	return err
}

// wantRefusal checks the 409 and the code the Portal picks its message by.
func wantRefusal(t *testing.T, err error, code string) {
	t.Helper()
	wantStatus(t, err, http.StatusConflict)
	var detailed interface{ PublicDetails() map[string]any }
	if !errors.As(err, &detailed) || detailed.PublicDetails()["code"] != code {
		t.Fatalf("error %v, want code %q", err, code)
	}
}

// Approving goes through the manager's own review, which also values the
// expense and tells the Register. The general actions would do neither.
func TestAnExpenseFromTheTillIsNotApprovedOrEditedHere(t *testing.T) {
	api, ctx := reviewAPI(t, testutil.OpenDB(t))
	for entryID, till := range map[int64]struct{ base, status string }{51: {"", "pending"}, 52: {"11.17", "approved"}} {
		expense := tillExpense(ctx, t, api, entryID, till.base)
		wantRefusal(t, review(ctx, api, expense.GetId(), "approved"), "register_expense_needs_review")
		_, err := api.UpdateExpense(ctx, &financeexpensesv1.UpdateExpenseRequest{Id: expense.GetId(), Body: &financeexpensesv1.UpdateExpenseBody{
			Amount: 11.17, Currency: "USD", Description: "Taxi", PaymentMethod: "cash", ExpenseDate: "2026-12-15",
		}})
		wantRefusal(t, err, "register_expense_needs_review")
		if got := storedExpense(ctx, t, api, entryID); got.GetStatus() != till.status || got.GetAmount() != expense.GetAmount() || got.GetCurrency() != expense.GetCurrency() {
			t.Fatalf("expense after the refusals %+v", got)
		}
	}
}

// An expense typed in Finance is approved in whatever currency it was given.
func TestAnExpenseTypedInFinanceIsApprovedAsBefore(t *testing.T) {
	api, ctx := reviewAPI(t, testutil.OpenDB(t))
	created, err := api.CreateExpense(ctx, &financeexpensesv1.CreateExpenseRequest{Amount: 1000000, Currency: "LBP", Description: "Rent", ExpenseDate: "2026-12-15"})
	if err != nil {
		t.Fatal(err)
	}
	if err := review(ctx, api, created.GetExpenseId(), "approved"); err != nil {
		t.Fatalf("approve: %v", err)
	}
}

// The Register entry's cash is already in the journal, and nothing reverses it
// yet. So a till expense keeps its state, with or without a value, while one
// typed in Finance can still be rejected.
func TestAnExpenseFromTheTillIsNotRejected(t *testing.T) {
	api, ctx := reviewAPI(t, testutil.OpenDB(t))
	for entryID, till := range map[int64]struct{ base, status string }{61: {"", "pending"}, 62: {"11.17", "approved"}} {
		expense := tillExpense(ctx, t, api, entryID, till.base)
		wantRefusal(t, review(ctx, api, expense.GetId(), "rejected"), "register_expense_not_rejectable")
		if got := storedExpense(ctx, t, api, entryID).GetStatus(); got != till.status {
			t.Fatalf("status of entry %d after the refusal = %q, want %q", entryID, got, till.status)
		}
	}

	typed, err := api.CreateExpense(ctx, &financeexpensesv1.CreateExpenseRequest{Amount: 5, Currency: "USD", Description: "Rent", ExpenseDate: "2026-12-15"})
	if err != nil {
		t.Fatal(err)
	}
	if err := review(ctx, api, typed.GetExpenseId(), "rejected"); err != nil {
		t.Fatalf("reject an expense typed in Finance: %v", err)
	}
}
