package infrastructure

import (
	"context"
	"database/sql"
	"strings"
)

// InsightsReader serves read-only supplier lookups to Insights.
type InsightsReader struct {
	pool *sql.DB
}

func NewInsightsReader(db *sql.DB) *InsightsReader {
	return &InsightsReader{pool: db}
}

func (r *InsightsReader) InsightsSupplierNames(ctx context.Context, businessID int64, ids []int64) (map[int64]string, error) {
	unique := make([]int64, 0, len(ids))
	seen := make(map[int64]struct{}, len(ids))
	for _, id := range ids {
		if id <= 0 {
			continue
		}
		if _, ok := seen[id]; ok {
			continue
		}
		seen[id] = struct{}{}
		unique = append(unique, id)
	}
	out := make(map[int64]string, len(unique))
	if len(unique) == 0 {
		return out, nil
	}

	placeholders := strings.Repeat("?,", len(unique))
	placeholders = placeholders[:len(placeholders)-1]
	args := make([]any, 0, len(unique)+1)
	args = append(args, businessID)
	for _, id := range unique {
		args = append(args, id)
	}

	query := "SELECT id, name FROM erp_suppliers WHERE business_id = ? AND id IN (" + placeholders + ")" // #nosec G202 -- placeholders only, values are bound via args.
	rows, err := r.pool.QueryContext(ctx, query, args...)
	if err != nil {
		return nil, err
	}
	defer rows.Close()

	for rows.Next() {
		var id int64
		var name string
		if err := rows.Scan(&id, &name); err != nil {
			return nil, err
		}
		out[id] = strings.TrimSpace(name)
	}
	if err := rows.Err(); err != nil {
		return nil, err
	}
	return out, nil
}
