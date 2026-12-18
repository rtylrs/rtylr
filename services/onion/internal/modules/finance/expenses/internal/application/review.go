package application

import (
	"context"
	"errors"
	"time"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/finance/expenses/internal/domain"
	"github.com/voxire/onion/internal/platform/currency"
	"github.com/voxire/onion/internal/platform/logger"
)

// ErrReviewUnavailable is a review on a server that was not connected to the
// Register or to the business's currencies.
var ErrReviewUnavailable = errors.New("register expense review is not configured")

// UserNameReader gives the display name of one of the business's people.
type UserNameReader func(ctx context.Context, businessID, userID int64) (string, error)

// RegisterReviews is what the review of a till expense needs from outside
// Finance.
type RegisterReviews struct {
	// Entries is the POS side: the Register entry that follows the review.
	Entries poscontract.RegisterExpenseReviews
	// Quotes gives the business's own currency, and values what was paid.
	Quotes currency.QuoteReader
	Names  UserNameReader
}

// SetRegisterReviews connects the review of till expenses.
func (s *Service) SetRegisterReviews(reviews RegisterReviews) {
	s.reviews = reviews
}

// ReviewRegisterExpense confirms or corrects an expense paid at the till. The
// expense is the truth: once it is written the review stands, and the Register
// entry follows now or, when the POS cannot take it, later.
func (s *Service) ReviewRegisterExpense(ctx context.Context, in domain.ReviewInput) (domain.Expense, error) {
	if s.reviews.Entries == nil || s.reviews.Quotes == nil {
		return domain.Expense{}, ErrReviewUnavailable
	}
	in, err := in.Normalize()
	if err != nil {
		return domain.Expense{}, err
	}
	// What was paid never changes, so its quote can be read before the
	// expense is held.
	stored, err := s.repo.GetByID(ctx, in.BusinessID, in.ExpenseID)
	if err != nil {
		return domain.Expense{}, err
	}
	if !stored.FromRegister() {
		return domain.Expense{}, domain.ErrNotRegisterExpense
	}
	quote, err := s.reviews.Quotes.Quote(ctx, in.BusinessID, paidCurrency(stored))
	if err != nil {
		return domain.Expense{}, err
	}
	expense, err := s.repo.ReviewRegisterExpense(ctx, in.BusinessID, in.ExpenseID, s.userName(ctx, in.BusinessID, in.ReviewerID),
		func(current domain.ReviewedExpense) (*domain.Review, error) {
			return domain.DecideReview(current, in, quote, time.Now())
		})
	if errors.Is(err, domain.ErrReviewStale) {
		// The manager saw an old version, which may be the one still cached.
		// Left there, looking again would show it again.
		invalidateExpensesScope(ctx, in.BusinessID)
	}
	if err != nil {
		return domain.Expense{}, err
	}
	invalidateExpensesScope(ctx, in.BusinessID)
	s.followUp(ctx, expense)
	return expense, nil
}

// followUp delivers the expense's reviews to the Register and never fails its
// caller: the fact delivers them again.
func (s *Service) followUp(ctx context.Context, expense domain.Expense) {
	if err := s.deliverReviews(ctx, expense); err != nil {
		logger.Ctx(ctx).Warn("expense review not at the register yet",
			logger.Error(err), logger.Any("business_id", expense.BusinessID), logger.Any("expense_id", expense.ID))
	}
}

// deliverReviews gives the Register entry every review it does not have yet,
// oldest first. Starting from the entry's own version, and not from one
// review, is what catches it up after a delivery that was lost.
func (s *Service) deliverReviews(ctx context.Context, expense domain.Expense) error {
	if s.reviews.Entries == nil || !expense.FromRegister() || expense.SourceID == nil || expense.ReviewVersion == 0 {
		return nil
	}
	entry, found, err := s.reviews.Entries.ReviewedEntry(ctx, expense.BusinessID, *expense.SourceID)
	if err != nil {
		return err
	}
	if !found {
		// Nothing follows the review, and no later try would change that.
		logger.Ctx(ctx).Warn("register entry of a reviewed expense not found",
			logger.Any("business_id", expense.BusinessID), logger.Any("expense_id", expense.ID))
		return nil
	}
	return s.deliverSince(ctx, expense, entry.ReviewVersion)
}

func (s *Service) deliverSince(ctx context.Context, expense domain.Expense, version int32) error {
	for version < expense.ReviewVersion {
		version++
		review, err := s.repo.RegisterExpenseReview(ctx, expense.BusinessID, expense.ID, version)
		if err != nil {
			return err
		}
		if err := s.reviews.Entries.ApplyExpenseReview(ctx, expense.BusinessID, review); err != nil {
			return err
		}
	}
	return nil
}

// DeliverReviews is the backup behind ReviewRegisterExpense, run from the
// review's fact. An error leaves the fact to be delivered again.
func (s *Service) DeliverReviews(ctx context.Context, businessID, expenseID int64) error {
	if s.reviews.Entries == nil {
		return ErrReviewUnavailable
	}
	expense, err := s.repo.GetByID(ctx, businessID, expenseID)
	if errors.Is(err, domain.ErrExpenseNotFound) {
		return nil
	}
	if err != nil {
		return err
	}
	return s.deliverReviews(ctx, expense)
}

// RegisterDetails is what a manager sees beside an expense paid at the till.
type RegisterDetails struct {
	CashierName  string
	LocationName string
	BaseCurrency string
	NeedsRate    bool
	ReviewerName string
}

// RegisterDetails reads who paid the expense and where, and catches the
// Register entry up when it missed a review. Only the business's currency is
// required; a name that cannot be read is left out.
func (s *Service) RegisterDetails(ctx context.Context, expense domain.Expense) (RegisterDetails, error) {
	var details RegisterDetails
	if s.reviews.Entries == nil || s.reviews.Quotes == nil {
		return details, ErrReviewUnavailable
	}
	quote, err := s.reviews.Quotes.Quote(ctx, expense.BusinessID, paidCurrency(expense))
	if err != nil {
		return details, err
	}
	details.BaseCurrency, details.NeedsRate = quote.Base.Code, expense.NeedsRate(quote.Base.Code)
	if expense.ReviewedBy > 0 {
		details.ReviewerName = s.userName(ctx, expense.BusinessID, expense.ReviewedBy)
	}
	if expense.SourceID == nil {
		return details, nil
	}
	entry, found, err := s.reviews.Entries.ReviewedEntry(ctx, expense.BusinessID, *expense.SourceID)
	if err != nil || !found {
		if err != nil {
			logger.Ctx(ctx).Warn("register entry of an expense not read", logger.Error(err), logger.Any("expense_id", expense.ID))
		}
		return details, nil
	}
	details.LocationName, details.CashierName = entry.LocationName, entry.CashierName
	if details.CashierName == "" {
		details.CashierName = s.userName(ctx, expense.BusinessID, entry.CashierID)
	}
	if entry.ReviewVersion < expense.ReviewVersion {
		if err := s.deliverSince(ctx, expense, entry.ReviewVersion); err != nil {
			logger.Ctx(ctx).Warn("expense review not at the register yet", logger.Error(err), logger.Any("expense_id", expense.ID))
		}
	}
	return details, nil
}

func (s *Service) userName(ctx context.Context, businessID, userID int64) string {
	if s.reviews.Names == nil || userID <= 0 {
		return ""
	}
	name, err := s.reviews.Names(ctx, businessID, userID)
	if err != nil {
		logger.Ctx(ctx).Warn("user name not read", logger.Error(err), logger.Any("user_id", userID))
	}
	return name
}

func paidCurrency(expense domain.Expense) string {
	if expense.OriginalCurrency != "" {
		return expense.OriginalCurrency
	}
	return expense.Currency
}
