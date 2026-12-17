package api

import (
	"context"
	"database/sql"
	"testing"

	moduleinfra "github.com/voxire/onion/internal/modules/finance/expenses/internal/infrastructure"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/finance/expenses/internal/application"
	"github.com/voxire/onion/internal/modules/finance/expenses/internal/domain"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/currency"
	"github.com/voxire/onion/internal/testutil"
	financeexpensesv1 "github.com/voxire/voxie/gen/go/finance/expenses/v1"
	posexpensecategoryv1 "github.com/voxire/voxie/gen/go/pos/expense_category/v1"
)

func TestDirectAuthorizationMatrix(t *testing.T) {
	cases := []testutil.DirectAuthorizationCase{
		{Name: "pos register lists expense categories", App: authorization.AppPOS, Permission: "pos:register:use", Call: func(ctx context.Context) (any, error) {
			api := &POSExpenseCategoryAPI{Service: application.NewService(ctx, moduleinfra.NewRepository(testutil.DirectAuthorizationDB(ctx)))}
			return api.ListRegisterExpenseCategories(ctx, &posexpensecategoryv1.ListRegisterExpenseCategoriesRequest{LocationId: 3001})
		}},
		{Name: "finance expenses view", App: authorization.AppFinance, Permission: "finance:expenses:view", Call: func(ctx context.Context) (any, error) {
			response, err := NewExpensesAPI(application.NewService(ctx, moduleinfra.NewRepository(testutil.DirectAuthorizationDB(ctx)))).ListExpenses(ctx, nil)
			return response, err
		}},
		{Name: "finance expenses create", App: authorization.AppFinance, Permission: "finance:expenses:create", Call: func(ctx context.Context) (any, error) {
			response, err := NewExpensesAPI(application.NewService(ctx, moduleinfra.NewRepository(testutil.DirectAuthorizationDB(ctx)))).CreateExpense(ctx, &financeexpensesv1.CreateExpenseRequest{Amount: 10, Currency: "USD", Description: "Authorization Probe", ExpenseDate: "2026-08-27"})
			return response, err
		}},
		{Name: "finance expense categories create", App: authorization.AppFinance, Permission: "finance:expenses:create", Call: func(ctx context.Context) (any, error) {
			response, err := NewExpensesAPI(application.NewService(ctx, moduleinfra.NewRepository(testutil.DirectAuthorizationDB(ctx)))).CreateExpenseCategory(ctx, &financeexpensesv1.CreateExpenseCategoryRequest{Name: "Authorization Probe"})
			return response, err
		}},
		{Name: "finance expense categories delete", App: authorization.AppFinance, Permission: "finance:expenses:create", Call: func(ctx context.Context) (any, error) {
			response, err := NewExpensesAPI(application.NewService(ctx, moduleinfra.NewRepository(testutil.DirectAuthorizationDB(ctx)))).DeleteExpenseCategory(ctx, &financeexpensesv1.DeleteExpenseCategoryRequest{Id: 1})
			return response, err
		}},
		{Name: "finance expenses approve", App: authorization.AppFinance, Permission: "finance:expenses:approve", Call: func(ctx context.Context) (any, error) {
			response, err := NewExpensesAPI(application.NewService(ctx, moduleinfra.NewRepository(testutil.DirectAuthorizationDB(ctx)))).UpdateExpenseStatus(ctx, &financeexpensesv1.UpdateExpenseStatusRequest{Id: 1, Body: &financeexpensesv1.UpdateExpenseStatusBody{Status: "approved"}})
			return response, err
		}},
	}
	testutil.RunDirectAuthorizationCases(t, cases)
}

// dollarQuotes is a business whose own currency is the dollar.
type dollarQuotes struct{}

func (dollarQuotes) Quote(context.Context, int64, string) (currency.Quote, error) {
	usd := currency.Currency{Code: "USD", MinorUnits: 2}
	return currency.Quote{Base: usd, Currency: usd, Accepted: true}, nil
}

// noRegisterEntries is a POS without the entry: the review stands all the same.
type noRegisterEntries struct{}

func (noRegisterEntries) ReviewedEntry(context.Context, int64, int64) (poscontract.ReviewedRegisterEntry, bool, error) {
	return poscontract.ReviewedRegisterEntry{}, false, nil
}

func (noRegisterEntries) ApplyExpenseReview(context.Context, int64, poscontract.RegisterExpenseReview) error {
	return nil
}

// The review needs an expense paid at the till, which no Finance operation can
// create. Its id is high and it comes after the matrix above, whose approve
// case expects the expense typed there to be the first one.
func TestDirectAuthorizationMatrixOfTheRegisterReview(t *testing.T) {
	const businessID, expenseID, entryID = int64(1001), int64(990001), int64(990001)
	testutil.WithDirectAuthorizationDB(t, func(ctx context.Context, db *sql.DB) {
		service := application.NewService(ctx, moduleinfra.NewRepository(db))
		service.SetRegisterReviews(application.RegisterReviews{Entries: noRegisterEntries{}, Quotes: dollarQuotes{}})
		if _, err := db.ExecContext(ctx, `INSERT INTO finance_expenses
			(id, business_id, owner_id, amount, currency, description, expense_date, status, source_type, source_id, review_status)
			VALUES (?, ?, ?, 5, 'USD', 'Authorization Probe', '2026-12-15', 'approved', ?, ?, 'pending')`,
			expenseID, businessID, businessID, domain.SourceRegisterEntry, entryID); err != nil {
			t.Fatal(err)
		}
		version := int32(0)
		testutil.RunDirectAuthorizationCases(t, []testutil.DirectAuthorizationCase{
			{Name: "finance register expense review", App: authorization.AppFinance, Permission: "finance:expenses:approve", Call: func(ctx context.Context) (any, error) {
				return NewExpensesAPI(service).ReviewRegisterExpense(ctx, &financeexpensesv1.ReviewRegisterExpenseRequest{
					Id: expenseID, Body: &financeexpensesv1.ReviewRegisterExpenseBody{Action: "confirm", ReviewVersion: &version},
				})
			}},
		})
	})
}
