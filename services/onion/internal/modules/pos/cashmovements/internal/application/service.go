package application

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"time"

	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/domain"
	"github.com/voxire/onion/internal/platform/cache/cacher"
	cacheKeys "github.com/voxire/onion/internal/platform/cache/keys"
	"github.com/voxire/onion/internal/platform/currency"
)

const (
	posCashMovementsScope = "pos_cash_movements"
	posCashMovementsTTL   = 30 * time.Second
)

type Service struct {
	repo   repository
	quotes currency.QuoteReader
	now    func() time.Time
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
			return existing, true, nil
		}
		if !errors.Is(findErr, sql.ErrNoRows) {
			return domain.CashMovement{}, false, findErr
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
		return entry, true, nil
	}
	invalidatePosCashMovementsScope(ctx, input.BusinessID)
	entry, err := s.repo.Get(ctx, input.BusinessID, id)
	if err != nil {
		return domain.CashMovement{}, false, err
	}
	return entry, false, nil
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
		return entry, nil
	}
	invalidatePosCashMovementsScope(ctx, businessID)
	return entry, nil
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
	Get(ctx context.Context, businessID, id int64) (domain.CashMovement, error)
	GetByClientEntryID(ctx context.Context, businessID int64, clientEntryID string) (domain.CashMovement, error)
	ListBySession(ctx context.Context, businessID, sessionID int64) ([]domain.CashMovement, error)
	ListSafeBalances(ctx context.Context, businessID, locationID int64) ([]domain.PlaceBalance, error)
	AttachReceipt(ctx context.Context, businessID, branchID, id int64, attachmentURL string) (bool, error)
}
