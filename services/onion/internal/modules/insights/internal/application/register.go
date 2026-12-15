package application

import (
	"context"

	"github.com/voxire/onion/internal/modules/insights/internal/domain"
)

func (s *Service) ListRegisterLocations(ctx context.Context, businessID int64, page, limit int32) ([]domain.RegisterLocation, int64, int32, int32, error) {
	page = normalizePage(page)
	if limit <= 0 {
		limit = 50
	}
	if limit > 100 {
		limit = 100
	}
	locations, total, err := s.repo.ListRegisterLocations(ctx, businessID, limit, pageOffset(page, limit))
	if err != nil {
		return nil, 0, page, limit, err
	}
	return locations, total, page, limit, nil
}

func (s *Service) GetRegisterCashOutReport(ctx context.Context, businessID int64, query domain.CashOutQuery) (domain.CashOutReport, error) {
	query.Page = normalizePage(query.Page)
	if query.Limit <= 0 {
		query.Limit = 20
	}
	if query.Limit > 100 {
		query.Limit = 100
	}
	return s.repo.GetRegisterCashOutReport(ctx, businessID, query)
}

func (s *Service) GetRegisterDrawerDifferencesReport(ctx context.Context, businessID int64, query domain.DrawerDifferencesQuery) (domain.DrawerDifferencesReport, error) {
	query.Page = normalizePage(query.Page)
	if query.Limit <= 0 {
		query.Limit = 20
	}
	if query.Limit > 100 {
		query.Limit = 100
	}
	return s.repo.GetRegisterDrawerDifferencesReport(ctx, businessID, query)
}

func (s *Service) GetRegisterWasteCostReport(ctx context.Context, businessID int64, query domain.WasteCostQuery) (domain.WasteCostReport, error) {
	query.Page = normalizePage(query.Page)
	if query.Limit <= 0 {
		query.Limit = 20
	}
	if query.Limit > 100 {
		query.Limit = 100
	}
	return s.repo.GetRegisterWasteCostReport(ctx, businessID, query)
}
