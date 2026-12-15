package sessions

import (
	"context"
	"database/sql"
	"time"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	moduleinfra "github.com/voxire/onion/internal/modules/pos/sessions/internal/infrastructure"
)

// InsightsReader exposes read-only drawer close differences to Insights.
type InsightsReader struct {
	reader *moduleinfra.InsightsReader
}

func NewInsightsReader(db *sql.DB) *InsightsReader {
	return &InsightsReader{reader: moduleinfra.NewInsightsReader(db)}
}

func (r *InsightsReader) InsightsDrawerCounts(
	ctx context.Context,
	businessID int64,
	from, to time.Time,
	locationID *int64,
) (poscontract.RegisterDrawerCountsResult, error) {
	return r.reader.InsightsDrawerCounts(ctx, businessID, from, to, locationID)
}
