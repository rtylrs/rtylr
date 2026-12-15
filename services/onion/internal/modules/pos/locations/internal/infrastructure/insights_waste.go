package infrastructure

import (
	"context"
	"database/sql"
	"strconv"
	"strings"
	"time"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
)

const insightsPOSLocationMetaSQL = `
SELECT
	id,
	COALESCE(name, '') AS name,
	COALESCE(warehouse_id, 0) AS warehouse_id
FROM pos_locations
WHERE business_id = ?
ORDER BY id ASC`

const insightsLegacyWasteSQL = `
SELECT
	m.id,
	m.branch_id,
	COALESCE(l.name, '') AS branch_name,
	m.product_id,
	CAST(ABS(m.quantity) AS CHAR) AS quantity_str,
	m.created_at
FROM pos_stock_movements m
LEFT JOIN pos_locations l ON l.id = m.branch_id AND l.business_id = m.business_id
WHERE m.business_id = ?
  AND m.type = 'waste'
  AND m.created_at >= ?
  AND m.created_at < ?
  AND (? = 0 OR m.branch_id = ?)
ORDER BY m.id ASC`

// InsightsWasteReader serves read-only POS location metadata and legacy
// pos_stock_movements waste rows to Insights.
type InsightsWasteReader struct {
	pool *sql.DB
}

func NewInsightsWasteReader(db *sql.DB) *InsightsWasteReader {
	return &InsightsWasteReader{pool: db}
}

func (r *InsightsWasteReader) InsightsPOSLocationsMeta(
	ctx context.Context,
	businessID int64,
) ([]poscontract.RegisterPOSLocationMeta, error) {
	rows, err := r.pool.QueryContext(ctx, insightsPOSLocationMetaSQL, businessID)
	if err != nil {
		return nil, err
	}
	defer rows.Close()

	var out []poscontract.RegisterPOSLocationMeta
	for rows.Next() {
		var m poscontract.RegisterPOSLocationMeta
		if err := rows.Scan(&m.ID, &m.Name, &m.WarehouseID); err != nil {
			return nil, err
		}
		m.Name = strings.TrimSpace(m.Name)
		out = append(out, m)
	}
	return out, rows.Err()
}

func (r *InsightsWasteReader) InsightsLegacyWasteMovements(
	ctx context.Context,
	businessID int64,
	from, to time.Time,
	locationID *int64,
) ([]poscontract.RegisterLegacyWasteRow, error) {
	var locID int64
	if locationID != nil && *locationID > 0 {
		locID = *locationID
	}
	rows, err := r.pool.QueryContext(
		ctx,
		insightsLegacyWasteSQL,
		businessID,
		from.UTC(),
		to.UTC(),
		locID,
		locID,
	)
	if err != nil {
		return nil, err
	}
	defer rows.Close()

	var out []poscontract.RegisterLegacyWasteRow
	for rows.Next() {
		var row poscontract.RegisterLegacyWasteRow
		var qtyStr string
		if err := rows.Scan(&row.ID, &row.BranchID, &row.BranchName, &row.ProductID, &qtyStr, &row.CreatedAt); err != nil {
			return nil, err
		}
		qty, ok := parsePositiveDecimalThousandths(qtyStr)
		if !ok || qty <= 0 {
			continue
		}
		row.BranchName = strings.TrimSpace(row.BranchName)
		row.QuantityThousandths = qty
		out = append(out, row)
	}
	return out, rows.Err()
}

// parsePositiveDecimalThousandths parses a non-negative decimal string into
// exact thousandths without converting through float64.
func parsePositiveDecimalThousandths(raw string) (int64, bool) {
	s := strings.TrimSpace(raw)
	if s == "" {
		return 0, false
	}
	s = strings.TrimPrefix(s, "+")
	if strings.HasPrefix(s, "-") {
		s = strings.TrimPrefix(s, "-")
	}
	parts := strings.SplitN(s, ".", 2)
	wholeStr := parts[0]
	if wholeStr == "" {
		wholeStr = "0"
	}
	whole, err := strconv.ParseInt(wholeStr, 10, 64)
	if err != nil || whole < 0 {
		return 0, false
	}
	var frac int64
	if len(parts) == 2 {
		f := parts[1]
		if len(f) > 3 {
			f = f[:3]
		}
		for len(f) < 3 {
			f += "0"
		}
		frac, err = strconv.ParseInt(f, 10, 64)
		if err != nil || frac < 0 {
			return 0, false
		}
	}
	return whole*1000 + frac, true
}
