package infrastructure

import (
	"context"
	"database/sql"
	"strings"
	"time"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/platform/currency"
)

const countedCloseCountsSQL = `
SELECT
	s.id AS session_id,
	COALESCE(pu.id, 0) AS pos_user_id,
	COALESCE(pu.user_id, 0) AS pos_user_account_id,
	COALESCE(pu.name, '') AS pos_user_name,
	s.staff_id,
	UPPER(TRIM(COALESCE(NULLIF(TRIM(cc.currency), ''), NULLIF(TRIM(l.currency), ''), ''))) AS effective_currency,
	CAST(COALESCE(cc.difference, cc.counted - cc.expected) AS DECIMAL(19,3)) AS diff_amount
FROM pos_session_close_counts cc
INNER JOIN pos_sessions s ON s.id = cc.session_id AND s.business_id = cc.business_id
LEFT JOIN pos_locations l ON l.id = s.location_id AND l.business_id = s.business_id
LEFT JOIN pos_users pu ON pu.id = s.pos_user_id AND pu.business_id = s.business_id
WHERE cc.business_id = ?
  AND s.business_id = ?
  AND s.status = 'closed'
  AND s.closed_at IS NOT NULL
  AND s.closed_at >= ?
  AND s.closed_at < ?
  AND (? = 0 OR s.location_id = ?)
  AND cc.counted IS NOT NULL
ORDER BY s.id ASC, effective_currency ASC`

const legacySessionDifferencesSQL = `
SELECT
	s.id AS session_id,
	COALESCE(pu.id, 0) AS pos_user_id,
	COALESCE(pu.user_id, 0) AS pos_user_account_id,
	COALESCE(pu.name, '') AS pos_user_name,
	s.staff_id,
	UPPER(TRIM(COALESCE(NULLIF(TRIM(l.currency), ''), ''))) AS effective_currency,
	CAST(COALESCE(s.cash_difference, s.closing_cash - s.expected_cash) AS DECIMAL(19,3)) AS diff_amount
FROM pos_sessions s
LEFT JOIN pos_locations l ON l.id = s.location_id AND l.business_id = s.business_id
LEFT JOIN pos_users pu ON pu.id = s.pos_user_id AND pu.business_id = s.business_id
WHERE s.business_id = ?
  AND s.status = 'closed'
  AND s.closed_at IS NOT NULL
  AND s.closed_at >= ?
  AND s.closed_at < ?
  AND (? = 0 OR s.location_id = ?)
  AND NOT EXISTS (
      SELECT 1
      FROM pos_session_close_counts cc
      WHERE cc.business_id = s.business_id AND cc.session_id = s.id
  )
  AND (s.cash_difference IS NOT NULL OR (s.closing_cash IS NOT NULL AND s.expected_cash IS NOT NULL))
ORDER BY s.id ASC`

const openSessionsExcludedSQL = `
SELECT COUNT(*)
FROM pos_sessions s
WHERE s.business_id = ?
  AND (s.status = 'open' OR s.closed_at IS NULL)
  AND s.opened_at >= ?
  AND s.opened_at < ?
  AND (? = 0 OR s.location_id = ?)`

const uncountedClosedSessionsSQL = `
SELECT COUNT(*)
FROM pos_sessions s
WHERE s.business_id = ?
  AND s.status = 'closed'
  AND s.closed_at IS NOT NULL
  AND s.closed_at >= ?
  AND s.closed_at < ?
  AND (? = 0 OR s.location_id = ?)
  AND (
      (
          EXISTS (
              SELECT 1
              FROM pos_session_close_counts cc
              WHERE cc.business_id = s.business_id AND cc.session_id = s.id
          )
          AND NOT EXISTS (
              SELECT 1
              FROM pos_session_close_counts cc
              WHERE cc.business_id = s.business_id AND cc.session_id = s.id AND cc.counted IS NOT NULL
          )
      )
      OR (
          NOT EXISTS (
              SELECT 1
              FROM pos_session_close_counts cc
              WHERE cc.business_id = s.business_id AND cc.session_id = s.id
          )
          AND s.cash_difference IS NULL
          AND (s.closing_cash IS NULL OR s.expected_cash IS NULL)
      )
  )`

const uncountedCurrencyCountsSQL = `
SELECT COUNT(*)
FROM pos_session_close_counts cc
INNER JOIN pos_sessions s ON s.id = cc.session_id AND s.business_id = cc.business_id
WHERE cc.business_id = ?
  AND s.business_id = ?
  AND s.status = 'closed'
  AND s.closed_at IS NOT NULL
  AND s.closed_at >= ?
  AND s.closed_at < ?
  AND (? = 0 OR s.location_id = ?)
  AND cc.counted IS NULL`

// InsightsReader serves read-only session close difference queries to Insights.
type InsightsReader struct {
	pool *sql.DB
}

func NewInsightsReader(db *sql.DB) *InsightsReader {
	return &InsightsReader{pool: db}
}

func (r *InsightsReader) InsightsDrawerCounts(
	ctx context.Context,
	businessID int64,
	from, to time.Time,
	locationID *int64,
) (poscontract.RegisterDrawerCountsResult, error) {
	var locID int64
	if locationID != nil && *locationID > 0 {
		locID = *locationID
	}
	fromUTC, toUTC := from.UTC(), to.UTC()

	result := poscontract.RegisterDrawerCountsResult{}

	// Read all five queries under one read-only REPEATABLE READ snapshot so
	// totals and exclusion counts always describe the same point in time.
	tx, err := r.pool.BeginTx(ctx, &sql.TxOptions{
		Isolation: sql.LevelRepeatableRead,
		ReadOnly:  true,
	})
	if err != nil {
		return poscontract.RegisterDrawerCountsResult{}, err
	}
	defer func() { _ = tx.Rollback() }()

	// 1. Primary source: pos_session_close_counts where counted IS NOT NULL.
	ccRows, err := tx.QueryContext(ctx, countedCloseCountsSQL, businessID, businessID, fromUTC, toUTC, locID, locID)
	if err != nil {
		return poscontract.RegisterDrawerCountsResult{}, err
	}

	seenSessions := make(map[int64]struct{})
	for ccRows.Next() {
		row, err := scanDrawerCountRow(ccRows)
		if err != nil {
			_ = ccRows.Close()
			return poscontract.RegisterDrawerCountsResult{}, err
		}
		seenSessions[row.SessionID] = struct{}{}
		result.Rows = append(result.Rows, row)
	}
	if err := ccRows.Err(); err != nil {
		_ = ccRows.Close()
		return poscontract.RegisterDrawerCountsResult{}, err
	}
	if err := ccRows.Close(); err != nil {
		return poscontract.RegisterDrawerCountsResult{}, err
	}

	// 2. Legacy fallback: pos_sessions with NO row in pos_session_close_counts.
	legacyRows, err := tx.QueryContext(ctx, legacySessionDifferencesSQL, businessID, fromUTC, toUTC, locID, locID)
	if err != nil {
		return poscontract.RegisterDrawerCountsResult{}, err
	}

	for legacyRows.Next() {
		row, err := scanDrawerCountRow(legacyRows)
		if err != nil {
			_ = legacyRows.Close()
			return poscontract.RegisterDrawerCountsResult{}, err
		}
		if _, dup := seenSessions[row.SessionID]; dup {
			continue
		}
		seenSessions[row.SessionID] = struct{}{}
		result.Rows = append(result.Rows, row)
	}
	if err := legacyRows.Err(); err != nil {
		_ = legacyRows.Close()
		return poscontract.RegisterDrawerCountsResult{}, err
	}
	if err := legacyRows.Close(); err != nil {
		return poscontract.RegisterDrawerCountsResult{}, err
	}

	// 3. Excluded counts (open sessions, closed-without-count sessions, and null currency counts).
	if err := tx.QueryRowContext(ctx, openSessionsExcludedSQL, businessID, fromUTC, toUTC, locID, locID).Scan(&result.OpenSessionsExcluded); err != nil {
		return poscontract.RegisterDrawerCountsResult{}, err
	}
	if err := tx.QueryRowContext(ctx, uncountedClosedSessionsSQL, businessID, fromUTC, toUTC, locID, locID).Scan(&result.UncountedSessionsExcluded); err != nil {
		return poscontract.RegisterDrawerCountsResult{}, err
	}
	if err := tx.QueryRowContext(ctx, uncountedCurrencyCountsSQL, businessID, businessID, fromUTC, toUTC, locID, locID).Scan(&result.UncountedCurrencyCountsSkipped); err != nil {
		return poscontract.RegisterDrawerCountsResult{}, err
	}

	return result, nil
}

func scanDrawerCountRow(rows *sql.Rows) (poscontract.RegisterDrawerCountRow, error) {
	var row poscontract.RegisterDrawerCountRow
	var diff currency.Amount
	if err := rows.Scan(
		&row.SessionID,
		&row.PosUserID,
		&row.PosUserAccountID,
		&row.PosUserName,
		&row.StaffID,
		&row.Currency,
		&diff,
	); err != nil {
		return poscontract.RegisterDrawerCountRow{}, err
	}
	row.PosUserName = strings.TrimSpace(row.PosUserName)
	row.Currency = currency.Normalize(row.Currency)
	row.Difference = diff
	return row, nil
}
