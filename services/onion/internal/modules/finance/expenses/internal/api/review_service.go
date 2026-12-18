package api

import (
	"context"
	"errors"
	"net/http"
	"time"

	"github.com/voxire/onion/internal/modules/finance/expenses/internal/application"
	"github.com/voxire/onion/internal/modules/finance/expenses/internal/domain"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/platform/tenant"
	financeexpensesv1 "github.com/voxire/voxie/gen/go/finance/expenses/v1"
)

// ReviewRegisterExpense confirms or corrects an expense a cashier paid at the
// till.
func (a *ExpensesAPI) ReviewRegisterExpense(ctx context.Context, req *financeexpensesv1.ReviewRegisterExpenseRequest) (*financeexpensesv1.ReviewRegisterExpenseResponse, error) {
	user, permissionErr := requireExpenseUserPermission(ctx, "finance:expenses:approve")
	if permissionErr != nil {
		return nil, permissionErr
	}
	businessID, err := tenant.ResolveBusinessID(ctx, user.BusinessID, user.UserID)
	if err != nil {
		return nil, onekiterrors.PermissionDenied()
	}
	body := req.GetBody()
	if body == nil || body.ReviewVersion == nil {
		return nil, expenseStatusError(http.StatusBadRequest, "The review version is required")
	}
	expense, reviewErr := a.Service.ReviewRegisterExpense(ctx, domain.ReviewInput{
		BusinessID:   businessID,
		ExpenseID:    req.GetId(),
		ReviewerID:   user.UserID,
		Action:       body.GetAction(),
		Version:      body.GetReviewVersion(),
		CategoryID:   body.CategoryId,
		Description:  body.GetDescription(),
		Vendor:       body.GetVendor(),
		Reference:    body.GetReference(),
		ExchangeRate: body.GetExchangeRate(),
		Reason:       body.GetReason(),
	})
	if reviewErr != nil {
		return nil, reviewError(ctx, reviewErr)
	}
	expense.ReceiptURL = a.signReceiptURL(ctx, businessID, expense.ReceiptURL)
	return &financeexpensesv1.ReviewRegisterExpenseResponse{Expense: newExpensePayload(expense)}, nil
}

func reviewError(ctx context.Context, err error) error {
	switch {
	case errors.Is(err, domain.ErrExpenseNotFound):
		return expenseStatusError(http.StatusNotFound, "Expense not found")
	case errors.Is(err, domain.ErrInvalidReview):
		return expenseStatusError(http.StatusBadRequest, err.Error())
	case errors.Is(err, domain.ErrInvalidRate):
		return expenseRefusal(http.StatusBadRequest, "invalid_exchange_rate", "The exchange rate must be a positive number")
	case errors.Is(err, domain.ErrCategoryNotFound):
		return expenseRefusal(http.StatusBadRequest, "expense_category_not_found", "Expense category not found")
	case errors.Is(err, domain.ErrNotRegisterExpense):
		return expenseRefusal(http.StatusConflict, "not_register_expense", "Only an expense from the Register is reviewed this way")
	case errors.Is(err, domain.ErrReviewStale):
		return expenseRefusal(http.StatusConflict, "expense_review_stale", "Someone else reviewed this expense in the meantime. Look at it again before you decide")
	case errors.Is(err, domain.ErrExpenseNotValued):
		return expenseRefusal(http.StatusConflict, "expense_not_valued", "This expense has no exchange rate yet. Correct it with a rate to give it its value in your business currency")
	case errors.Is(err, domain.ErrRateNotNeeded):
		return expenseRefusal(http.StatusConflict, "exchange_rate_not_needed", "This expense was paid in your business currency, so it takes no exchange rate")
	case errors.Is(err, domain.ErrNothingToCorrect):
		return expenseRefusal(http.StatusConflict, "nothing_to_correct", "Nothing was changed. Confirm the expense to keep it as recorded")
	case errors.Is(err, application.ErrReviewUnavailable):
		return expenseStatusError(http.StatusServiceUnavailable, "Expenses from the Register cannot be reviewed right now")
	}
	logger.Ctx(ctx).Error("Failed to review register expense", logger.Error(err))
	return expenseStatusError(http.StatusInternalServerError, "Failed to review the expense")
}

// registerDetails is what a manager sees beside an expense paid at the till,
// and nil for one entered in Finance.
func (a *ExpensesAPI) registerDetails(ctx context.Context, expense domain.Expense) (*financeexpensesv1.RegisterExpenseDetails, error) {
	if !expense.FromRegister() {
		return nil, nil
	}
	details, err := a.Service.RegisterDetails(ctx, expense)
	if errors.Is(err, application.ErrReviewUnavailable) {
		return nil, nil
	}
	if err != nil {
		logger.Ctx(ctx).Error("Failed to read register expense details", logger.Error(err))
		return nil, expenseStatusError(http.StatusInternalServerError, "Failed to get expense")
	}
	payload := &financeexpensesv1.RegisterExpenseDetails{BaseCurrency: details.BaseCurrency, NeedsRate: details.NeedsRate}
	if !expense.ReviewedAt.IsZero() {
		reviewedAt := expense.ReviewedAt.UTC().Format(time.RFC3339)
		payload.ReviewedAt = &reviewedAt
	}
	setText(&payload.CashierName, details.CashierName)
	setText(&payload.LocationName, details.LocationName)
	setText(&payload.ReviewedByName, details.ReviewerName)
	setText(&payload.ReviewReason, expense.ReviewReason)
	return payload, nil
}

func setText(to **string, value string) {
	if value != "" {
		*to = &value
	}
}
