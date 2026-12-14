package application

import (
	"context"

	"github.com/voxire/onion/internal/modules/erp/recipes/internal/domain"
)

type repository interface {
	Get(ctx context.Context, businessID, productID int64) (domain.Recipe, error)
	Save(ctx context.Context, input domain.SaveInput) (domain.Recipe, error)
}

type Service struct {
	repo repository
}

func NewService(repo repository) *Service {
	return &Service{repo: repo}
}

func (s *Service) Get(ctx context.Context, businessID, productID int64) (domain.Recipe, error) {
	return s.repo.Get(ctx, businessID, productID)
}

func (s *Service) Save(ctx context.Context, input domain.SaveInput) (domain.Recipe, error) {
	if err := domain.ValidateLines(input.ProductID, input.Lines); err != nil {
		return domain.Recipe{}, err
	}
	return s.repo.Save(ctx, input)
}
