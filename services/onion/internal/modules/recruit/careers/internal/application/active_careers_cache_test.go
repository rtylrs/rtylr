package application

import (
	"context"
	"testing"

	"github.com/voxire/onion/internal/modules/recruit/careers/internal/domain"
	"github.com/voxire/onion/internal/platform/cache/cacher"
)

type activeCareersRepo struct {
	repository
	careers []domain.Career
}

func (r *activeCareersRepo) GetActiveCareers(context.Context) ([]domain.Career, error) {
	return r.careers, nil
}

func TestActiveCareersShowANewJobAfterTheCacheIsCleared(t *testing.T) {
	ctx := context.Background()
	if err := cacher.InitializeLocalCache(ctx); err != nil {
		t.Fatalf("InitializeLocalCache: %v", err)
	}
	repo := &activeCareersRepo{careers: []domain.Career{{Id: 1}}}
	service := NewService(repo)
	if careers, err := service.GetActiveCareers(ctx); err != nil || len(careers) != 1 {
		t.Fatalf("first read = %d careers, %v; want 1", len(careers), err)
	}

	repo.careers = []domain.Career{{Id: 2}, {Id: 1}}
	if careers, _ := service.GetActiveCareers(ctx); len(careers) != 1 {
		t.Fatalf("second read = %d careers, want the cached 1", len(careers))
	}

	InvalidateActiveCareersCache(ctx)

	if careers, err := service.GetActiveCareers(ctx); err != nil || len(careers) != 2 {
		t.Fatalf("read after the clear = %d careers, %v; want 2", len(careers), err)
	}
}
