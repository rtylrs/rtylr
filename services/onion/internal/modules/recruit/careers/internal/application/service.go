package application

import (
	"context"
	"time"

	"github.com/voxire/onion/internal/modules/recruit/careers/internal/domain"
	"github.com/voxire/onion/internal/platform/cache/cacher"
	"github.com/voxire/onion/internal/platform/logger"
)

const careersCatalogKey = "cache:careers:active"

type Service struct {
	repo     repository
	notifier domain.ApplicationNotifier
}

func NewService(repo repository) *Service {
	return &Service{repo: repo}
}

func (s *Service) SetNotifier(notifier domain.ApplicationNotifier) {
	s.notifier = notifier
}

const notifyTimeout = 15 * time.Second

func (s *Service) NotifyNewApplication(ctx context.Context, notice domain.ApplicationNotice) {
	if s.notifier == nil {
		return
	}
	notifyCtx, cancel := context.WithTimeout(context.WithoutCancel(ctx), notifyTimeout)
	defer cancel()
	if err := s.notifier.Notify(notifyCtx, notice); err != nil {
		logger.Ctx(notifyCtx).Warn("recruit: failed to notify recruiters of new application",
			logger.Any("business_id", notice.BusinessID),
			logger.Any("submission_id", notice.SubmissionID),
			logger.Error(err),
		)
	}
}

func (s *Service) ResolveApplicationNotice(ctx context.Context, businessID, submissionID int64) {
	if s.notifier == nil {
		return
	}
	resolveCtx, cancel := context.WithTimeout(context.WithoutCancel(ctx), notifyTimeout)
	defer cancel()
	if err := s.notifier.Resolve(resolveCtx, businessID, submissionID); err != nil {
		logger.Ctx(resolveCtx).Warn("recruit: failed to resolve application notification",
			logger.Any("business_id", businessID),
			logger.Any("submission_id", submissionID),
			logger.Error(err),
		)
	}
}

// GetActiveCareers is a public/global read; cached under a single fixed key
// with a long TTL (manual flush or restart picks up new jobs).
func (s *Service) GetActiveCareers(ctx context.Context) ([]domain.Career, error) {
	return cacher.Of[[]domain.Career]().GetOrComputeSingle(ctx, careersCatalogKey,
		func(ctx context.Context) ([]domain.Career, error) {
			return s.repo.GetActiveCareers(ctx)
		},
		cacher.WithExpiry(ctx, 15*time.Minute),
	)
}

// InvalidateActiveCareersCache busts the cached public careers catalogue.
// Exposed so other code that writes into the shared careers table (e.g.
// the voxhire module) can invalidate it without needing careers' internal
// domain/cache types.
func InvalidateActiveCareersCache(ctx context.Context) {
	cacher.InvalidateTypedScope[[]domain.Career](ctx, careersCatalogKey)
}
