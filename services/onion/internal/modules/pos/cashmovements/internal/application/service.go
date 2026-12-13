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
)

const (
	posCashMovementsScope = "pos_cash_movements"
	posCashMovementsTTL   = 30 * time.Second
)

type Service struct {
	repo repository
	now  func() time.Time
}

func NewService(_ context.Context, repo repository) *Service {
	return &Service{repo: repo, now: time.Now}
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
// set and nothing new is written.
func (s *Service) CreateEntry(ctx context.Context, input domain.CreateCashMovementInput) (domain.CashMovement, bool, error) {
	if input.PaymentMethod == "" {
		input.PaymentMethod = domain.PaymentMethodCash
	}
	if input.ReviewStatus == "" {
		input.ReviewStatus = domain.ReviewPending
	}
	currency, err := domain.NormalizeCurrency(input.Currency)
	if err != nil {
		return domain.CashMovement{}, false, fmt.Errorf("%w: %v", domain.ErrInvalidEntry, err)
	}
	input.Currency = currency
	if err := domain.ValidateCreateCashMovementInput(input, s.now()); err != nil {
		return domain.CashMovement{}, false, fmt.Errorf("%w: %v", domain.ErrInvalidEntry, err)
	}

	id, err := s.repo.Create(ctx, input)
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
	Create(ctx context.Context, input domain.CreateCashMovementInput) (int64, error)
	Get(ctx context.Context, businessID, id int64) (domain.CashMovement, error)
	GetByClientEntryID(ctx context.Context, businessID int64, clientEntryID string) (domain.CashMovement, error)
	ListBySession(ctx context.Context, businessID, sessionID int64) ([]domain.CashMovement, error)
	ListSafeBalances(ctx context.Context, businessID, locationID int64) ([]domain.PlaceBalance, error)
	AttachReceipt(ctx context.Context, businessID, branchID, id int64, attachmentURL string) (bool, error)
}
