package infrastructure

import (
	"context"
	"strings"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/platform/currency"
)

func (r *Repository) InsightsLocationExists(ctx context.Context, businessID, locationID int64) (bool, error) {
	var exists bool
	err := r.pool.QueryRowContext(ctx, `
		SELECT EXISTS(
			SELECT 1
			FROM pos_locations
			WHERE business_id = ? AND id = ?
		)`, businessID, locationID).Scan(&exists)
	return exists, err
}

func (r *Repository) InsightsListLocations(ctx context.Context, businessID int64, limit, offset int32) ([]poscontract.RegisterLocation, int64, error) {
	var total int64
	if err := r.pool.QueryRowContext(ctx, `
		SELECT COUNT(*)
		FROM pos_locations
		WHERE business_id = ?`, businessID).Scan(&total); err != nil {
		return nil, 0, err
	}

	rows, err := r.pool.QueryContext(ctx, `
		SELECT id, name, COALESCE(is_active, 1), COALESCE(currency, '')
		FROM pos_locations
		WHERE business_id = ?
		ORDER BY name ASC, id ASC
		LIMIT ? OFFSET ?`, businessID, limit, offset)
	if err != nil {
		return nil, 0, err
	}
	defer rows.Close()

	out := make([]poscontract.RegisterLocation, 0)
	for rows.Next() {
		var loc poscontract.RegisterLocation
		var active int
		if err := rows.Scan(&loc.ID, &loc.Name, &active, &loc.Currency); err != nil {
			return nil, 0, err
		}
		loc.Name = strings.TrimSpace(loc.Name)
		loc.IsActive = active != 0
		loc.Currency = currency.Normalize(loc.Currency)
		out = append(out, loc)
	}
	if err := rows.Err(); err != nil {
		return nil, 0, err
	}
	return out, total, nil
}
