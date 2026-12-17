package application

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"strings"
	"time"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/domain"
	"github.com/voxire/onion/internal/platform/cache/cacher"
	cacheKeys "github.com/voxire/onion/internal/platform/cache/keys"
	"github.com/voxire/onion/internal/platform/currency"
	"github.com/voxire/onion/internal/platform/logger"
)

const (
	posCashMovementsScope = "pos_cash_movements"
	posCashMovementsTTL   = 30 * time.Second
)

type Service struct {
	repo      repository
	quotes    currency.QuoteReader
	customers CustomerExistsReader
	hooks     []poscontract.RegisterEntryHook
	now       func() time.Time
	// posting decides whether a business's Register entries post to the
	// Finance journal, and on which day. Zero means none do.
	posting FinancePosting
	// expenses is Finance's side of an expense paid at the till. Nil refuses
	// expenses.
	expenses poscontract.RegisterExpenses
}

// SetRegisterExpenses connects expenses paid at the till to Finance.
func (s *Service) SetRegisterExpenses(expenses poscontract.RegisterExpenses) {
	s.expenses = expenses
}

// checkExpense refuses an expense that would not reach Finance. A category the
// business does not have is left out rather than refused: the till only offers
// the business's own, so it was deleted while the entry waited offline, and
// the cash has already left the drawer. The expense reaches Finance with no
// category, and once approved it cannot be given one.
func (s *Service) checkExpense(ctx context.Context, input *domain.CreateCashMovementInput) error {
	if input.Type != domain.TypeExpense {
		return nil
	}
	if !input.PostToFinance || s.expenses == nil {
		return domain.ErrExpensesUnavailable
	}
	if input.CategoryID == nil {
		return nil
	}
	exists, err := s.expenses.ExpenseCategoryExists(ctx, input.BusinessID, *input.CategoryID)
	if err != nil {
		return fmt.Errorf("check expense category %d: %w", *input.CategoryID, err)
	}
	if !exists {
		logger.Ctx(ctx).Warn("register expense category not found, left out",
			logger.Any("business_id", input.BusinessID), logger.Any("category_id", *input.CategoryID))
		input.CategoryID = nil
	}
	return nil
}

// recordExpense creates the entry's Finance expense, or fills in the receipt
// photo of the one it has. It does nothing for another type of entry.
func (s *Service) recordExpense(ctx context.Context, entry domain.CashMovement) error {
	if entry.Type != domain.TypeExpense || s.expenses == nil {
		return nil
	}
	var timezone string
	if s.posting.Timezone != nil {
		var err error
		if timezone, err = s.posting.Timezone(ctx, entry.BusinessID); err != nil {
			return fmt.Errorf("read the reporting time zone of business %d: %w", entry.BusinessID, err)
		}
	}
	recorded, err := s.repo.RecordedEntry(ctx, entry.BusinessID, entry.ID, timezone)
	if err != nil {
		return err
	}
	return s.expenses.RecordRegisterExpense(ctx, entry.BusinessID, entry.ID, recorded)
}

// FinancePosting decides, per business, whether a Register entry publishes
// the fact Finance posts it from. Either lookup failing refuses the entry, so
// the till retries it later instead of recording it without its posting.
type FinancePosting struct {
	Enabled func(ctx context.Context, businessID int64) (bool, error)
	// Timezone is the business's reporting time zone: an entry posts on the
	// day it was made there.
	Timezone func(ctx context.Context, businessID int64) (string, error)
}

func (s *Service) SetFinancePosting(posting FinancePosting) {
	s.posting = posting
}

func (s *Service) financePosting(ctx context.Context, businessID int64) (posts bool, timezone string, err error) {
	if s.posting.Enabled == nil {
		return false, "", nil
	}
	posts, err = s.posting.Enabled(ctx, businessID)
	if err != nil {
		return false, "", fmt.Errorf("decide whether business %d posts register entries: %w", businessID, err)
	}
	if !posts || s.posting.Timezone == nil {
		return posts, "", nil
	}
	timezone, err = s.posting.Timezone(ctx, businessID)
	if err != nil {
		return false, "", fmt.Errorf("read the reporting time zone of business %d: %w", businessID, err)
	}
	return true, timezone, nil
}

// CustomerExistsReader answers whether a customer belongs to the business.
// CRM owns customers, so the Register takes it injected.
type CustomerExistsReader func(ctx context.Context, businessID, customerID int64) (bool, error)

// SetCustomerExistsReader sets how a customer payment or deposit checks its
// customer. Without it every customer entry is refused.
func (s *Service) SetCustomerExistsReader(read CustomerExistsReader) {
	s.customers = read
}

// AddEntryHooks adds hooks that act on every Register entry once recorded.
func (s *Service) AddEntryHooks(hooks ...poscontract.RegisterEntryHook) {
	s.hooks = append(s.hooks, hooks...)
}

// NewService takes Organization's quotes: which currencies a business
// accepts, their decimals and rates, and the rate gap threshold.
func NewService(_ context.Context, repo repository, quotes currency.QuoteReader) *Service {
	return &Service{repo: repo, quotes: quotes, now: time.Now}
}

func invalidatePosCashMovementsScope(ctx context.Context, businessID int64) {
	cacher.InvalidateScope(ctx, cacheKeys.ScopedPrefix(posCashMovementsScope, businessID))
}

func (s *Service) ListBySession(ctx context.Context, businessID, sessionID int64) ([]domain.CashMovement, error) {
	key := cacheKeys.Scoped(posCashMovementsScope, businessID, fmt.Sprintf("sess=%d|domain=v4", sessionID))
	return cacher.Of[[]domain.CashMovement]().GetOrComputeSingle(ctx, key,
		func(ctx context.Context) ([]domain.CashMovement, error) {
			return s.repo.ListBySession(ctx, businessID, sessionID)
		},
		cacher.WithExpiry(ctx, posCashMovementsTTL),
	)
}

// CreateEntry records a Register entry. When the client entry id was already
// recorded for this business, the existing entry is returned with duplicate
// set and nothing new is written: a replay gets the entry as first stored,
// even if the rate or the accepted currencies changed since.
func (s *Service) CreateEntry(ctx context.Context, input domain.CreateCashMovementInput) (domain.CashMovement, bool, error) {
	if input.PaymentMethod == "" {
		input.PaymentMethod = domain.PaymentMethodCash
	}
	if input.ReviewStatus == "" {
		input.ReviewStatus = domain.ReviewPending
	}
	code, err := domain.NormalizeCurrency(input.Currency)
	if err != nil {
		return domain.CashMovement{}, false, fmt.Errorf("%w: %v", domain.ErrInvalidEntry, err)
	}
	input.Currency = code
	tillRate, err := domain.ParseTillRate(input.TillRate)
	if err != nil {
		return domain.CashMovement{}, false, fmt.Errorf("%w: %w", domain.ErrInvalidEntry, err)
	}
	input.TillRate = tillRate
	if err := domain.ValidateCreateCashMovementInput(input, s.now()); err != nil {
		return domain.CashMovement{}, false, fmt.Errorf("%w: %v", domain.ErrInvalidEntry, err)
	}

	if input.ClientEntryID != nil {
		existing, findErr := s.repo.GetByClientEntryID(ctx, input.BusinessID, *input.ClientEntryID)
		if findErr == nil {
			// The caller is authorized for the location it sent, so an entry
			// stored at another location of the business stays hidden.
			if existing.BranchID != input.BranchID {
				return domain.CashMovement{}, false, domain.ErrEntryNotFound
			}
			return existing, true, s.runHooks(ctx, existing)
		}
		if !errors.Is(findErr, sql.ErrNoRows) {
			return domain.CashMovement{}, false, findErr
		}
	}

	if domain.IsCustomerType(input.Type) {
		if err := s.requireCustomer(ctx, input.BusinessID, input.CustomerID); err != nil {
			return domain.CashMovement{}, false, err
		}
	}

	quote, err := s.quote(ctx, input)
	if err != nil {
		return domain.CashMovement{}, false, err
	}
	if !input.Amount.Fits(quote.Currency.MinorUnits) {
		return domain.CashMovement{}, false, domain.ErrTooManyDecimals
	}
	decision, err := domain.DecideRate(input.Amount, quote, input.TillRate)
	if err != nil {
		return domain.CashMovement{}, false, fmt.Errorf("%w: %w", domain.ErrInvalidEntry, err)
	}
	input.Currency = quote.Currency.Code

	posts, timezone, err := s.financePosting(ctx, input.BusinessID)
	if err != nil {
		return domain.CashMovement{}, false, err
	}
	input.PostToFinance, input.PostingTimezone = posts, timezone
	if err := s.checkExpense(ctx, &input); err != nil {
		return domain.CashMovement{}, false, err
	}
	id, err := s.repo.Create(ctx, input, quote.Base.Code, decision)
	duplicate := errors.Is(err, domain.ErrDuplicateEntry)
	if err != nil && !duplicate {
		return domain.CashMovement{}, false, err
	}
	if duplicate {
		entry, findErr := s.repo.GetByClientEntryID(ctx, input.BusinessID, *input.ClientEntryID)
		if findErr != nil {
			return domain.CashMovement{}, false, findErr
		}
		return entry, true, s.runHooks(ctx, entry)
	}
	invalidatePosCashMovementsScope(ctx, input.BusinessID)
	entry, err := s.repo.Get(ctx, input.BusinessID, id)
	if err != nil {
		return domain.CashMovement{}, false, err
	}
	// The cash has moved and the entry's fact will create the expense if this
	// does not, so a failure here never refuses the entry.
	if err := s.recordExpense(ctx, entry); err != nil {
		logger.Ctx(ctx).Warn("register expense left to its fact",
			logger.Any("business_id", entry.BusinessID), logger.Any("entry_id", entry.ID), logger.Error(err))
	}
	return entry, false, s.runHooks(ctx, entry)
}

func (s *Service) requireCustomer(ctx context.Context, businessID, customerID int64) error {
	if s.customers == nil {
		return domain.ErrCustomerNotFound
	}
	ok, err := s.customers(ctx, businessID, customerID)
	if err != nil {
		return err
	}
	if !ok {
		return domain.ErrCustomerNotFound
	}
	return nil
}

// runHooks hands a recorded entry to every hook. It runs for a first write
// and for every retry of the same entry, so a hook that failed before gets
// another go; each hook is idempotent by the entry's id. A failure leaves the
// entry recorded and reports ErrEntryNotApplied, so the till retries.
func (s *Service) runHooks(ctx context.Context, entry domain.CashMovement) error {
	if len(s.hooks) == 0 {
		return nil
	}
	occurredAt := entry.CreatedAt
	if entry.OccurredAt != nil {
		occurredAt = *entry.OccurredAt
	}
	recorded := poscontract.RegisterEntry{
		BusinessID:    entry.BusinessID,
		ID:            entry.ID,
		LocationID:    entry.BranchID,
		SessionID:     entry.SessionID,
		EmployeeID:    entry.EmployeeID,
		RecordedBy:    derefID(entry.RecordedByUserID),
		CustomerID:    entry.CustomerID,
		Type:          entry.Type,
		Currency:      entry.Currency,
		Amount:        entry.Amount.Format(entry.MinorUnits),
		PaymentMethod: entry.PaymentMethod,
		OccurredAt:    occurredAt.UTC(),
	}
	if entry.ClientEntryID != nil {
		recorded.ClientEntryID = *entry.ClientEntryID
	}
	for _, hook := range s.hooks {
		if err := hook.RegisterEntryRecorded(ctx, recorded); err != nil {
			return fmt.Errorf("%w: %w", domain.ErrEntryNotApplied, err)
		}
	}
	return nil
}

// CreateSwap records a currency swap: the Out leg leaves the drawer and the
// In leg comes in, each at its own rate and each flagged on its own when its
// rate is far from the server's. When the swap key was already recorded for
// this business, the stored swap is returned with duplicate set and nothing
// new is written.
func (s *Service) CreateSwap(ctx context.Context, input domain.CreateSwapInput) (domain.CurrencySwap, bool, error) {
	legs := []*domain.CreateCashMovementInput{&input.Out, &input.In}
	for i, leg := range legs {
		leg.Type = []string{domain.TypeSwapOut, domain.TypeSwapIn}[i]
		leg.PaymentMethod = domain.PaymentMethodCash
		leg.ReviewStatus = domain.ReviewPending
		leg.Source = ""
		leg.ClientEntryID = nil
		code, err := domain.NormalizeCurrency(leg.Currency)
		if err != nil {
			return domain.CurrencySwap{}, false, fmt.Errorf("%w: %w", domain.ErrInvalidEntry, err)
		}
		if code == "" {
			return domain.CurrencySwap{}, false, fmt.Errorf("%w: both currencies of a swap are required", domain.ErrInvalidEntry)
		}
		leg.Currency = code
		tillRate, err := domain.ParseTillRate(leg.TillRate)
		if err != nil {
			return domain.CurrencySwap{}, false, fmt.Errorf("%w: %w", domain.ErrInvalidEntry, err)
		}
		leg.TillRate = tillRate
		if err := domain.ValidateCreateCashMovementInput(*leg, s.now()); err != nil {
			return domain.CurrencySwap{}, false, fmt.Errorf("%w: %w", domain.ErrInvalidEntry, err)
		}
	}
	if input.Out.Currency == input.In.Currency {
		return domain.CurrencySwap{}, false, domain.ErrSameCurrency
	}
	key := strings.TrimSpace(*input.Out.SwapKey)

	if swap, found, err := s.storedSwap(ctx, input.Out.BusinessID, input.Out.BranchID, input.Out.SessionID, key); err != nil || found {
		return swap, found, err
	}

	var decisions [2]domain.RateDecision
	var base string
	for i, leg := range legs {
		quote, err := s.quote(ctx, *leg)
		if err != nil {
			return domain.CurrencySwap{}, false, err
		}
		if !leg.Amount.Fits(quote.Currency.MinorUnits) {
			return domain.CurrencySwap{}, false, domain.ErrTooManyDecimals
		}
		decision, err := domain.DecideRate(leg.Amount, quote, leg.TillRate)
		if err != nil {
			return domain.CurrencySwap{}, false, fmt.Errorf("%w: %w", domain.ErrInvalidEntry, err)
		}
		leg.Currency = quote.Currency.Code
		decisions[i] = decision
		base = quote.Base.Code
	}

	posts, timezone, err := s.financePosting(ctx, input.Out.BusinessID)
	if err != nil {
		return domain.CurrencySwap{}, false, err
	}
	input.Out.PostToFinance, input.In.PostToFinance = posts, posts
	input.Out.PostingTimezone, input.In.PostingTimezone = timezone, timezone
	err = s.repo.CreateSwap(ctx, input, base, decisions[0], decisions[1])
	duplicate := errors.Is(err, domain.ErrDuplicateEntry)
	if err != nil && !duplicate {
		return domain.CurrencySwap{}, false, err
	}
	if !duplicate {
		invalidatePosCashMovementsScope(ctx, input.Out.BusinessID)
	}
	swap, found, err := s.storedSwap(ctx, input.Out.BusinessID, input.Out.BranchID, input.Out.SessionID, key)
	if err != nil {
		return domain.CurrencySwap{}, false, err
	}
	if !found {
		return domain.CurrencySwap{}, false, domain.ErrEntryNotFound
	}
	return swap, duplicate, nil
}

// storedSwap reads a swap already recorded under key. A swap stored at another
// location of the business stays hidden: the caller is authorized for the
// location it sent, not for the whole business. So does one stored in another
// session, even at the same location: its legs count in that session's
// drawer, so returning them as this one's would lose the retried swap.
func (s *Service) storedSwap(ctx context.Context, businessID, branchID, sessionID int64, key string) (domain.CurrencySwap, bool, error) {
	legs, err := s.repo.ListSwapLegs(ctx, businessID, key)
	if err != nil {
		return domain.CurrencySwap{}, false, err
	}
	if len(legs) == 0 {
		return domain.CurrencySwap{}, false, nil
	}
	swap, err := domain.SwapFromLegs(key, legs)
	if err != nil {
		return domain.CurrencySwap{}, false, err
	}
	if swap.Out.BranchID != branchID || swap.In.BranchID != branchID ||
		swap.Out.SessionID != sessionID || swap.In.SessionID != sessionID {
		return domain.CurrencySwap{}, false, domain.ErrEntryNotFound
	}
	return swap, true, nil
}

// quote resolves the entry's currency, the location's when none was sent,
// and refuses one the business does not take. The location's own currency is
// always taken, as it was before businesses could accept more than one.
func (s *Service) quote(ctx context.Context, input domain.CreateCashMovementInput) (currency.Quote, error) {
	if s.quotes == nil {
		return currency.Quote{}, errors.New("cash movements: currency quotes not configured")
	}
	locationCurrency, err := s.repo.LocationCurrency(ctx, input.BusinessID, input.BranchID)
	if err != nil {
		return currency.Quote{}, err
	}
	code := input.Currency
	if code == "" {
		code = locationCurrency
	}
	quote, err := s.quotes.Quote(ctx, input.BusinessID, code)
	if errors.Is(err, sql.ErrNoRows) {
		return currency.Quote{}, domain.ErrLocationNotFound
	}
	if err != nil {
		return currency.Quote{}, err
	}
	if quote.Base.Code == "" {
		// A business with no base on record keeps the dollar, as entries
		// always did.
		quote.Base = currency.Currency{Code: "USD", MinorUnits: 2}
	}
	if code == "" || code == quote.Base.Code {
		quote.Currency, quote.Accepted, quote.Rate = quote.Base, true, "1"
	}
	if !quote.Accepted && quote.Currency.Code != locationCurrency {
		return currency.Quote{}, domain.ErrCurrencyNotAccepted
	}
	return quote, nil
}

// AttachReceipt adds the receipt photo to a Register entry recorded at
// branchID that has none, such as one made offline. Sending the photo it
// already has again succeeds, so a retried attach is safe; any other photo is
// never replaced.
func (s *Service) AttachReceipt(ctx context.Context, businessID, branchID, id int64, attachmentURL string) (domain.CashMovement, error) {
	attached, err := s.repo.AttachReceipt(ctx, businessID, branchID, id, attachmentURL)
	if err != nil {
		return domain.CashMovement{}, err
	}
	entry, err := s.repo.Get(ctx, businessID, id)
	if errors.Is(err, sql.ErrNoRows) {
		return domain.CashMovement{}, domain.ErrEntryNotFound
	}
	if err != nil {
		return domain.CashMovement{}, err
	}
	if !attached {
		if entry.BranchID != branchID || entry.ClientEntryID == nil {
			return domain.CashMovement{}, domain.ErrEntryNotFound
		}
		if entry.AttachmentURL == nil || *entry.AttachmentURL != attachmentURL {
			return domain.CashMovement{}, domain.ErrReceiptAttached
		}
		// An earlier attempt may have stored the photo and then failed to
		// give it to the expense.
		return entry, s.recordExpense(ctx, entry)
	}
	invalidatePosCashMovementsScope(ctx, businessID)
	// The entry's fact was published without this photo, so a failure is
	// returned for the till to retry: nothing else would deliver it.
	return entry, s.recordExpense(ctx, entry)
}

// create backs the legacy drop, pickup and adjust endpoints, which carry no
// client entry id and predate review.
func (s *Service) create(ctx context.Context, input domain.CreateCashMovementInput, kind string) (int64, error) {
	input.Type = kind
	input.ClientEntryID = nil
	input.Source = ""
	input.ReviewStatus = domain.ReviewNone
	entry, _, err := s.CreateEntry(ctx, input)
	if err != nil {
		return 0, err
	}
	return entry.ID, nil
}

func (s *Service) CashDrop(ctx context.Context, input domain.CreateCashMovementInput) (int64, error) {
	return s.create(ctx, input, domain.TypeDrop)
}

// CashPickup records a paid out. Every client that ever called it did so from
// the paid-out button, so it is stored as cash_out.
func (s *Service) CashPickup(ctx context.Context, input domain.CreateCashMovementInput) (int64, error) {
	return s.create(ctx, input, domain.TypeCashOut)
}

// CashAdjust records a paid in, stored as cash_in for the same reason.
func (s *Service) CashAdjust(ctx context.Context, input domain.CreateCashMovementInput) (int64, error) {
	return s.create(ctx, input, domain.TypeCashIn)
}

// SafeBalances returns the cash in a location's safe per currency.
func (s *Service) SafeBalances(ctx context.Context, businessID, locationID int64) ([]domain.PlaceBalance, error) {
	return s.repo.ListSafeBalances(ctx, businessID, locationID)
}

type repository interface {
	LocationCurrency(ctx context.Context, businessID, locationID int64) (string, error)
	Create(ctx context.Context, input domain.CreateCashMovementInput, baseCurrency string, rate domain.RateDecision) (int64, error)
	CreateSwap(ctx context.Context, input domain.CreateSwapInput, baseCurrency string, out, in domain.RateDecision) error
	ListSwapLegs(ctx context.Context, businessID int64, swapKey string) ([]domain.CashMovement, error)
	Get(ctx context.Context, businessID, id int64) (domain.CashMovement, error)
	GetByClientEntryID(ctx context.Context, businessID int64, clientEntryID string) (domain.CashMovement, error)
	ListBySession(ctx context.Context, businessID, sessionID int64) ([]domain.CashMovement, error)
	ListSafeBalances(ctx context.Context, businessID, locationID int64) ([]domain.PlaceBalance, error)
	AttachReceipt(ctx context.Context, businessID, branchID, id int64, attachmentURL string) (bool, error)
	ReviewedEntry(ctx context.Context, businessID, entryID int64) (poscontract.ReviewedRegisterEntry, error)
	ApplyExpenseReview(ctx context.Context, businessID int64, review poscontract.RegisterExpenseReview) error
	RecordedEntry(ctx context.Context, businessID, entryID int64, timezone string) (poscontract.RecordedRegisterEntry, error)
}

func derefID(id *int64) int64 {
	if id == nil {
		return 0
	}
	return *id
}
