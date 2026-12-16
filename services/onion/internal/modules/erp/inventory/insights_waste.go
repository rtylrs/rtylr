package inventory

import (
	"context"
	"database/sql"
	"time"

	erpcontract "github.com/voxire/onion/internal/contracts/erp"
	"github.com/voxire/onion/internal/modules/erp/inventory/internal/infrastructure"
)

// InsightsWasteReader exposes read-only ERP waste ledger, cost layer, and
// product cost resolution to Insights without leaking ERP tables.
type InsightsWasteReader struct {
	reader *infrastructure.InsightsWasteReader
}

func NewInsightsWasteReader(db *sql.DB) *InsightsWasteReader {
	return &InsightsWasteReader{reader: infrastructure.NewInsightsWasteReader(db)}
}

func (r *InsightsWasteReader) InsightsWasteEntries(
	ctx context.Context,
	businessID int64,
	from, to time.Time,
	posLocations []erpcontract.RegisterPOSLocationInput,
	filterLocationID *int64,
	legacyRows []erpcontract.RegisterLegacyWasteInput,
	defaultCurrency string,
) ([]erpcontract.RegisterWasteRow, error) {
	return r.reader.InsightsWasteEntries(
		ctx,
		businessID,
		from,
		to,
		posLocations,
		filterLocationID,
		legacyRows,
		defaultCurrency,
	)
}
