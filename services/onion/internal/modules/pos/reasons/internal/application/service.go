// Package application reads and saves a business's reason lists.
package application

import (
	"context"

	"github.com/voxire/onion/internal/modules/pos/reasons/internal/domain"
)

type repository interface {
	Get(ctx context.Context, businessID int64, kind string) (domain.List, error)
	Save(ctx context.Context, input domain.SaveInput) (domain.List, error)
}

type Service struct {
	repo repository
}

func NewService(repo repository) *Service {
	return &Service{repo: repo}
}

// Get reads one of the business's lists.
func (s *Service) Get(ctx context.Context, businessID int64, kind string) (domain.List, error) {
	if !domain.KnownKind(kind) {
		return domain.List{}, domain.ErrUnknownKind
	}
	return s.repo.Get(ctx, businessID, kind)
}

// Save checks a whole list and stores it as the next version.
func (s *Service) Save(ctx context.Context, input domain.SaveInput) (domain.List, error) {
	reasons, err := domain.Normalize(input.Kind, input.Reasons)
	if err != nil {
		return domain.List{}, err
	}
	input.Reasons = reasons
	return s.repo.Save(ctx, input)
}
