package application

import (
	"context"
	"database/sql"
	"errors"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/domain"
)

// ReviewedEntry reads the Register entry behind a till expense, and reports
// whether the business has it.
func (s *Service) ReviewedEntry(ctx context.Context, businessID, entryID int64) (poscontract.ReviewedRegisterEntry, bool, error) {
	entry, err := s.repo.ReviewedEntry(ctx, businessID, entryID)
	if errors.Is(err, sql.ErrNoRows) {
		return poscontract.ReviewedRegisterEntry{}, false, nil
	}
	return entry, err == nil, err
}

// Entry reads one Register entry of the business.
func (s *Service) Entry(ctx context.Context, businessID, entryID int64) (domain.CashMovement, error) {
	entry, err := s.repo.Get(ctx, businessID, entryID)
	if errors.Is(err, sql.ErrNoRows) {
		return domain.CashMovement{}, domain.ErrEntryNotFound
	}
	return entry, err
}

// ApplyExpenseReview brings the entry up to a review of its Finance expense. An
// entry that has this review or a later one stays as it is.
func (s *Service) ApplyExpenseReview(ctx context.Context, businessID int64, review poscontract.RegisterExpenseReview) error {
	if err := s.repo.ApplyExpenseReview(ctx, businessID, review); err != nil {
		return err
	}
	invalidatePosCashMovementsScope(ctx, businessID)
	return nil
}
