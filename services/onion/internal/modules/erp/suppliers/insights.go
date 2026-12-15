package suppliers

import (
	"context"
	"database/sql"

	moduleinfra "github.com/voxire/onion/internal/modules/erp/suppliers/internal/infrastructure"
)

// InsightsReader exposes read-only supplier lookups for Insights reports.
type InsightsReader struct {
	reader *moduleinfra.InsightsReader
}

func NewInsightsReader(db *sql.DB) *InsightsReader {
	return &InsightsReader{reader: moduleinfra.NewInsightsReader(db)}
}

func (r *InsightsReader) InsightsSupplierNames(ctx context.Context, businessID int64, ids []int64) (map[int64]string, error) {
	return r.reader.InsightsSupplierNames(ctx, businessID, ids)
}
