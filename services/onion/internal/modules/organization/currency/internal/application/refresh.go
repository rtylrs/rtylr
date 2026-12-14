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
	// Stored counts rates fetched and stored; Updated counts those whose value
	// changed.
	Stored  int
	Updated int
	// Skipped counts currencies the source published no usable rate for.
	// RefusedBases counts the distinct bases the source refuses outright, and
	// SkippedBusinesses the businesses on them. None of these fails the run:
	// they are data, not outages, and are logged once per pair or base.
	Skipped           int
	RefusedBases      int
	SkippedBusinesses int
	// Failures counts what should work and did not: a base the source could
	// not serve this run, or a business that could not be read or written.
	Failures int
}

// Run refreshes every business that accepts a currency besides its base. Each
// base currency is fetched once per run. A failure is logged and the run goes
// on; the run reports an error at the end when anything failed, so the job
// shows as failed.
func (r *Refresher) Run(ctx context.Context) error {
	result, err := r.refresh(ctx)
	if err != nil {
		return err
	}
	fields := []logger.Field{
		logger.Int("businesses", result.Businesses),
		logger.Int("stored", result.Stored),
		logger.Int("updated", result.Updated),
		logger.Int("skipped", result.Skipped),
		logger.Int("refused_bases", result.RefusedBases),
		logger.Int("skipped_businesses", result.SkippedBusinesses),
		logger.Int("failures", result.Failures),
	}
	if result.Failures > 0 {
		logger.Ctx(ctx).Warn("Exchange rate refresh finished with failures", fields...)
		return fmt.Errorf("exchange rate refresh: %d failures", result.Failures)
	}
	logger.Ctx(ctx).Info("Exchange rate refresh finished", fields...)
	return nil
}

// run holds what one refresh has learned so far, so each base is fetched once
// and each problem is logged once.
type run struct {
	published map[string]map[string]string
	refused   map[string]bool
	failed    map[string]bool
	missing   map[string]bool
	result    RefreshResult
}

func (r *Refresher) refresh(ctx context.Context) (RefreshResult, error) {
	state := &run{
		published: map[string]map[string]string{},
		refused:   map[string]bool{},
		failed:    map[string]bool{},
		missing:   map[string]bool{},
	}
	var after int64
	for {
		ids, err := r.store.BusinessesAcceptingCurrencies(ctx, after, refreshPage)
		if err != nil {
			return state.result, fmt.Errorf("list businesses: %w", err)
		}
		for _, businessID := range ids {
			if err := ctx.Err(); err != nil {
				return state.result, err
			}
			state.result.Businesses++
			r.refreshBusiness(ctx, businessID, state)
		}
		if len(ids) < refreshPage {
			return state.result, nil
		}
		after = ids[len(ids)-1]
	}
}

func (r *Refresher) refreshBusiness(ctx context.Context, businessID int64, state *run) {
	accepted, err := r.service.List(ctx, businessID)
	if err != nil {
		logger.Ctx(ctx).Error("Exchange rate refresh could not read a business's currencies", logger.Any("business_id", businessID), logger.Error(err))
		state.result.Failures++
		return
	}
	base := accepted[0].Code
	rates, ok := r.ratesFor(ctx, base, state)
	if !ok {
		return
	}
	for _, c := range accepted[1:] {
		raw, ok := rates[c.Code]
		rate, err := domain.RoundRate(raw)
		if !ok || err != nil {
			state.result.Skipped++
			if key := base + "/" + c.Code; !state.missing[key] {
				state.missing[key] = true
				logger.Ctx(ctx).Warn("Exchange rate source has no usable rate", logger.String("base", base), logger.String("code", c.Code), logger.String("rate", raw))
			}
			continue
		}
		changed, err := r.store.SetAutoRate(ctx, businessID, c.Code, rate)
		switch {
		case errors.Is(err, domain.ErrNotAccepted):
			// Removed since the list was read; nothing to refresh.
		case err != nil:
			logger.Ctx(ctx).Error("Exchange rate refresh could not store a rate", logger.Any("business_id", businessID), logger.String("code", c.Code), logger.Error(err))
			state.result.Failures++
		default:
			state.result.Stored++
			if changed {
				state.result.Updated++
			}
		}
	}
}

// ratesFor returns the rates published against base, fetching them on first
// use. A base the source refuses is skipped quietly after one warning; a base
// it could not serve this run is one failure, however many businesses use it.
func (r *Refresher) ratesFor(ctx context.Context, base string, state *run) (map[string]string, bool) {
	if rates, ok := state.published[base]; ok {
		return rates, true
	}
	if state.refused[base] {
		state.result.SkippedBusinesses++
		return nil, false
	}
	if state.failed[base] {
		return nil, false
	}
	rates, err := r.source.Latest(ctx, base)
	switch {
	case errors.Is(err, domain.ErrBaseRefused):
		state.refused[base] = true
		state.result.RefusedBases++
		state.result.SkippedBusinesses++
		logger.Ctx(ctx).Warn("Exchange rate source does not publish this base currency", logger.String("base", base), logger.Error(err))
		return nil, false
	case err != nil:
		state.failed[base] = true
		state.result.Failures++
		logger.Ctx(ctx).Error("Exchange rate source failed", logger.String("base", base), logger.Error(err))
		return nil, false
	}
	state.published[base] = rates
	return rates, true
}
