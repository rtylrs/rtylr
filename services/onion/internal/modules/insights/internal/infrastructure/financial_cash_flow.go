package infrastructure

import (
	"context"
	"time"

	"github.com/voxire/onion/internal/modules/insights/internal/domain"
	"github.com/voxire/onion/internal/platform/logger"
)

type CashFlowDayRow = domain.CashFlowDayRow

func (r *Repository) GetCashFlowSeries(ctx context.Context, businessID int64, from, to time.Time) ([]CashFlowDayRow, error) {
	days, err := r.sources.Finance.CashFlowByDay(ctx, businessID, from, to)
	if err != nil {
		logger.Ctx(ctx).Error("insights: daily cash flow failed", logger.Error(err))
		return nil, err
	}
	out := make([]CashFlowDayRow, 0, len(days))
	for _, day := range days {
		out = append(out, CashFlowDayRow(day))
	}
	return out, nil
}
