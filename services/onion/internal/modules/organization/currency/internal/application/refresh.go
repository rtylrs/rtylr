package application

import (
	"context"
	"errors"
	"fmt"

	"github.com/voxire/onion/internal/modules/organization/currency/internal/domain"
	"github.com/voxire/onion/internal/platform/logger"
)

// refreshPage is how many businesses the daily refresh reads at a time.
const refreshPage = 200

// RateSource publishes the latest rates against a base currency, as decimal
// text keyed by currency code.
type RateSource interface {
	Latest(ctx context.Context, base string) (map[string]string, error)
}

// RefreshStore is what the daily refresh needs from storage.
type RefreshStore interface {
	BusinessesAcceptingCurrencies(ctx context.Context, afterID int64, limit int) ([]int64, error)
	SetAutoRate(ctx context.Context, businessID int64, code, rate string) (bool, error)
}

// Refresher updates every business's automatic rates once a day. A manager's
// override stays in use; the automatic rate is kept beside it.
type Refresher struct {
	service *Service
	store   RefreshStore
	source  RateSource
}

func NewRefresher(service *Service, store RefreshStore, source RateSource) *Refresher {
	return &Refresher{service: service, store: store, source: source}
}

// RefreshResult counts what one run did.
type RefreshResult struct {
	Businesses int
	Updated    int
	Failures   int
}

// Run refreshes every business that accepts a currency besides its base. Each
// base currency is fetched once per run. A failure for one business or one
// base is logged and the run goes on; the run reports an error at the end when
// anything failed, so the job shows as failed.
func (r *Refresher) Run(ctx context.Context) error {
	result, err := r.refresh(ctx)
	logger.Ctx(ctx).Info("Exchange rate refresh finished",
		logger.Int("businesses", result.Businesses),
		logger.Int("updated", result.Updated),
		logger.Int("failures", result.Failures))
	if err != nil {
		return err
	}
	if result.Failures > 0 {
		return fmt.Errorf("exchange rate refresh: %d failures", result.Failures)
	}
	return nil
}

func (r *Refresher) refresh(ctx context.Context) (RefreshResult, error) {
	var result RefreshResult
	published := map[string]map[string]string{}
	unavailable := map[string]bool{}
	var after int64
	for {
		ids, err := r.store.BusinessesAcceptingCurrencies(ctx, after, refreshPage)
		if err != nil {
			return result, fmt.Errorf("list businesses: %w", err)
		}
		for _, businessID := range ids {
			if err := ctx.Err(); err != nil {
				return result, err
			}
			result.Businesses++
			updated, failures := r.refreshBusiness(ctx, businessID, published, unavailable)
			result.Updated += updated
			result.Failures += failures
		}
		if len(ids) < refreshPage {
			return result, nil
		}
		after = ids[len(ids)-1]
	}
}

func (r *Refresher) refreshBusiness(ctx context.Context, businessID int64, published map[string]map[string]string, unavailable map[string]bool) (updated, failures int) {
	accepted, err := r.service.List(ctx, businessID)
	if err != nil {
		logger.Ctx(ctx).Error("Exchange rate refresh could not read a business's currencies", logger.Any("business_id", businessID), logger.Error(err))
		return 0, 1
	}
	base := accepted[0].Code
	rates, ok := published[base]
	if !ok {
		if unavailable[base] {
			return 0, 1
		}
		rates, err = r.source.Latest(ctx, base)
		if err != nil {
			unavailable[base] = true
			logger.Ctx(ctx).Error("Exchange rate source failed", logger.String("base", base), logger.Error(err))
			return 0, 1
		}
		published[base] = rates
	}
	for _, c := range accepted[1:] {
		raw, ok := rates[c.Code]
		if !ok {
			logger.Ctx(ctx).Warn("Exchange rate source has no rate", logger.String("base", base), logger.String("code", c.Code))
			continue
		}
		rate, err := domain.RoundRate(raw)
		if err != nil {
			logger.Ctx(ctx).Warn("Exchange rate source sent an unusable rate", logger.String("base", base), logger.String("code", c.Code), logger.String("rate", raw))
			continue
		}
		changed, err := r.store.SetAutoRate(ctx, businessID, c.Code, rate)
		switch {
		case errors.Is(err, domain.ErrNotAccepted):
			// Removed since the list was read; nothing to refresh.
		case err != nil:
			logger.Ctx(ctx).Error("Exchange rate refresh could not store a rate", logger.Any("business_id", businessID), logger.String("code", c.Code), logger.Error(err))
			failures++
		case changed:
			updated++
		}
	}
	return updated, failures
}
