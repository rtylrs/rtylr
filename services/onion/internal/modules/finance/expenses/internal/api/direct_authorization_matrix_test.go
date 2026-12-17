package api

import (
	"context"
	"testing"

	moduleinfra "github.com/voxire/onion/internal/modules/finance/expenses/internal/infrastructure"

	"github.com/voxire/onion/internal/modules/finance/expenses/internal/application"
	"github.com/voxire/onion/internal/platform/authorization"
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
		{Name: "finance register expense review", App: authorization.AppFinance, Permission: "finance:expenses:approve", Call: func(ctx context.Context) (any, error) {
			response, err := NewExpensesAPI(application.NewService(ctx, moduleinfra.NewRepository(testutil.DirectAuthorizationDB(ctx)))).ReviewRegisterExpense(ctx, &financeexpensesv1.ReviewRegisterExpenseRequest{Id: 1, Body: &financeexpensesv1.ReviewRegisterExpenseBody{Action: "confirm"}})
			return response, err
		}},
	}
	testutil.RunDirectAuthorizationCases(t, cases)
}
