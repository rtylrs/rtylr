package locations

import (
	"context"
	"database/sql"
	"time"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/pos/locations/internal/infrastructure"
)

// InsightsWasteReader exposes read-only POS location metadata and legacy
// pos_stock_movements waste rows to Insights without leaking POS tables.
type InsightsWasteReader struct {
	reader *infrastructure.InsightsWasteReader
}

func NewInsightsWasteReader(db *sql.DB) *InsightsWasteReader {
	return &InsightsWasteReader{reader: infrastructure.NewInsightsWasteReader(db)}
}

func (r *InsightsWasteReader) InsightsPOSLocationsMeta(
	ctx context.Context,
	businessID int64,
) ([]poscontract.RegisterPOSLocationMeta, error) {
	return r.reader.InsightsPOSLocationsMeta(ctx, businessID)
}

func (r *InsightsWasteReader) InsightsLegacyWasteMovements(
	ctx context.Context,
	businessID int64,
	from, to time.Time,
	locationID *int64,
) ([]poscontract.RegisterLegacyWasteRow, error) {
	return r.reader.InsightsLegacyWasteMovements(ctx, businessID, from, to, locationID)
}
