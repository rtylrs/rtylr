package main

import (
	"context"
	"database/sql"
	"fmt"
)

func newMenuLocationValidator(db *sql.DB) func(context.Context, int64, int64) error {
	return func(vCtx context.Context, businessID, locationID int64) error {
		if locationID <= 0 {
			return nil
		}
		var exists int
		err := db.QueryRowContext(vCtx, `
			SELECT 1 FROM hr_locations WHERE id = ? AND business_id = ?
			UNION ALL
			SELECT 1 FROM pos_locations WHERE id = ? AND business_id = ?
			LIMIT 1`,
			locationID, businessID, locationID, businessID,
		).Scan(&exists)
		if err != nil {
			return fmt.Errorf("location %d does not belong to business", locationID)
		}
		return nil
	}
}

func newMenuTableValidator(db *sql.DB) func(context.Context, int64, int64) error {
	return func(vCtx context.Context, businessID, tableID int64) error {
		if tableID <= 0 {
			return nil
		}
		var exists int
		err := db.QueryRowContext(vCtx, `
			SELECT 1 FROM pos_tables WHERE id = ? AND business_id = ? LIMIT 1`,
			tableID, businessID,
		).Scan(&exists)
		if err != nil {
			return fmt.Errorf("table %d does not belong to business", tableID)
		}
		return nil
	}
}

func newMenuItemValidator(db *sql.DB) func(context.Context, int64, int64) error {
	return func(vCtx context.Context, businessID, menuItemID int64) error {
		if menuItemID <= 0 {
			return nil
		}
		var exists int
		err := db.QueryRowContext(vCtx, `
			SELECT 1 FROM erp_products WHERE id = ? AND business_id = ? LIMIT 1`,
			menuItemID, businessID,
		).Scan(&exists)
		if err != nil {
			return fmt.Errorf("menu item %d does not belong to business", menuItemID)
		}
		return nil
	}
}
