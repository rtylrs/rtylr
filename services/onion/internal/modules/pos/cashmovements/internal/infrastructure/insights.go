package infrastructure

import (
	"context"
	"database/sql"
	"fmt"
	"strings"
	"time"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/platform/currency"
)

const cashOutFilterSQL = `
FROM pos_cash_movements m
LEFT JOIN pos_locations l ON l.id = m.branch_id AND l.business_id = m.business_id
WHERE m.business_id = ?
  AND COALESCE(m.occurred_at, m.created_at) >= ?
  AND COALESCE(m.occurred_at, m.created_at) < ?
  AND (? = 0 OR m.branch_id = ?)
  AND LOWER(TRIM(m.type)) NOT IN ('drop', 'cash_in', 'swap_out', 'swap_in', 'customer_payment', 'customer_deposit', 'adjustment')
  AND LOWER(TRIM(m.to_place)) NOT IN ('drawer', 'safe', 'exchange', 'bank')
  AND LOWER(TRIM(m.review_status)) NOT IN ('voided', 'rejected')`

const cashOutMetricsSQL = `
    UPPER(TRIM(COALESCE(NULLIF(TRIM(m.currency), ''), NULLIF(TRIM(l.currency), ''), ''))) AS effective_currency,
    CASE WHEN m.base_amount IS NOT NULL THEN UPPER(TRIM(m.base_currency)) ELSE '' END AS effective_base_currency,
    COUNT(*) AS entry_count,
    CAST(COALESCE(SUM(m.amount), 0) AS DECIMAL(19,3)) AS total_amount,
    CAST(COALESCE(SUM(CASE WHEN m.base_amount IS NOT NULL THEN m.base_amount ELSE 0 END), 0) AS DECIMAL(19,3)) AS total_base_amount,
    SUM(CASE WHEN m.base_amount IS NOT NULL THEN 1 ELSE 0 END) AS base_amount_count,
    SUM(CASE WHEN m.base_amount IS NULL THEN 1 ELSE 0 END) AS missing_base_amount_count`

const cashOutByTypeSQL = `SELECT LOWER(TRIM(m.type)) AS group_key, 0 AS group_id, '' AS location_name,` +
	cashOutMetricsSQL + cashOutFilterSQL + `
GROUP BY LOWER(TRIM(m.type)), effective_currency, effective_base_currency
ORDER BY group_key ASC, effective_currency ASC, effective_base_currency ASC`

const cashOutByCategorySQL = `SELECT '' AS group_key, COALESCE(m.category_id, 0) AS group_id, '' AS location_name,` +
	cashOutMetricsSQL + cashOutFilterSQL + `
GROUP BY COALESCE(m.category_id, 0), effective_currency, effective_base_currency
ORDER BY group_id ASC, effective_currency ASC, effective_base_currency ASC`

const cashOutBySupplierSQL = `SELECT '' AS group_key, COALESCE(m.supplier_id, 0) AS group_id, '' AS location_name,` +
	cashOutMetricsSQL + cashOutFilterSQL + `
GROUP BY COALESCE(m.supplier_id, 0), effective_currency, effective_base_currency
ORDER BY group_id ASC, effective_currency ASC, effective_base_currency ASC`

const cashOutByLocationSQL = `SELECT '' AS group_key, COALESCE(l.id, 0) AS group_id, COALESCE(l.name, '') AS location_name,` +
	cashOutMetricsSQL + cashOutFilterSQL + `
GROUP BY COALESCE(l.id, 0), COALESCE(l.name, ''), effective_currency, effective_base_currency
ORDER BY group_id ASC, effective_currency ASC, effective_base_currency ASC`

// InsightsReader exposes read-only register cash queries for Insights without
// touching the cash movement write paths.
type InsightsReader struct {
	pool *sql.DB
}

func NewInsightsReader(db *sql.DB) *InsightsReader {
	return &InsightsReader{pool: db}
}

func (r *InsightsReader) InsightsCashOutBuckets(
	ctx context.Context,
	businessID int64,
	from, to time.Time,
	locationID *int64,
	groupBy poscontract.RegisterCashOutGroupBy,
) ([]poscontract.RegisterCashOutBucket, error) {
	var query string
	switch groupBy {
	case poscontract.RegisterCashOutGroupByType:
		query = cashOutByTypeSQL
	case poscontract.RegisterCashOutGroupByCategory:
		query = cashOutByCategorySQL
	case poscontract.RegisterCashOutGroupBySupplier:
		query = cashOutBySupplierSQL
	case poscontract.RegisterCashOutGroupByLocation:
		query = cashOutByLocationSQL
	default:
		return nil, fmt.Errorf("unsupported cash out group_by %q", groupBy)
	}

	var locID int64
	if locationID != nil && *locationID > 0 {
		locID = *locationID
	}

	rows, err := r.pool.QueryContext(ctx, query, businessID, from.UTC(), to.UTC(), locID, locID)
	if err != nil {
		return nil, err
	}
	defer rows.Close()

	var out []poscontract.RegisterCashOutBucket
	for rows.Next() {
		var b poscontract.RegisterCashOutBucket
		var amt, baseAmt currency.Amount
		if err := rows.Scan(
			&b.GroupKey,
			&b.GroupID,
			&b.LocationName,
			&b.Currency,
			&b.BaseCurrency,
			&b.EntryCount,
			&amt,
			&baseAmt,
			&b.BaseAmountCount,
			&b.MissingBaseAmountCount,
		); err != nil {
			return nil, err
		}
		b.GroupKey = strings.TrimSpace(b.GroupKey)
		b.LocationName = strings.TrimSpace(b.LocationName)
		b.Currency = currency.Normalize(b.Currency)
		b.BaseCurrency = currency.Normalize(b.BaseCurrency)
		b.Amount = amt
		b.BaseAmount = baseAmt
		out = append(out, b)
	}
	if err := rows.Err(); err != nil {
		return nil, err
	}
	return out, nil
}
