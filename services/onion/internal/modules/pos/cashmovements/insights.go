package cashmovements

import (
	"context"
	"database/sql"
	"time"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	moduleinfra "github.com/voxire/onion/internal/modules/pos/cashmovements/internal/infrastructure"
)

// InsightsReader serves read-only register cash aggregates to Insights.
type InsightsReader struct {
	reader *moduleinfra.InsightsReader
}

func NewInsightsReader(db *sql.DB) *InsightsReader {
	return &InsightsReader{reader: moduleinfra.NewInsightsReader(db)}
}

func (r *InsightsReader) InsightsCashOutBuckets(
	ctx context.Context,
	businessID int64,
	from, to time.Time,
	locationID *int64,
	groupBy poscontract.RegisterCashOutGroupBy,
) ([]poscontract.RegisterCashOutBucket, error) {
	return r.reader.InsightsCashOutBuckets(ctx, businessID, from, to, locationID, groupBy)
}
