package testutil

import (
	"context"
	"database/sql"
	"errors"
	"testing"
)

// SetDefaultWarehouse points a business's ERP Settings default warehouse at
// warehouseID for one test and puts back whatever was there afterwards: the
// previous value, or no settings row at all.
func SetDefaultWarehouse(t *testing.T, db *sql.DB, businessID, warehouseID int64) {
	t.Helper()
	ctx := context.Background()

	var previous int64
	err := db.QueryRowContext(ctx,
		`SELECT default_warehouse_id FROM erp_business_settings WHERE business_id = ?`, businessID,
	).Scan(&previous)
	hadRow := err == nil
	if err != nil && !errors.Is(err, sql.ErrNoRows) {
		t.Fatalf("read default warehouse: %v", err)
	}

	if _, err := db.ExecContext(ctx, `
		INSERT INTO erp_business_settings (business_id, default_warehouse_id) VALUES (?, ?)
		ON DUPLICATE KEY UPDATE default_warehouse_id = VALUES(default_warehouse_id)`,
		businessID, warehouseID,
	); err != nil {
		t.Fatalf("set default warehouse: %v", err)
	}

	t.Cleanup(func() {
		if hadRow {
			_, _ = db.ExecContext(context.Background(),
				`UPDATE erp_business_settings SET default_warehouse_id = ? WHERE business_id = ?`, previous, businessID)
			return
		}
		_, _ = db.ExecContext(context.Background(),
			`DELETE FROM erp_business_settings WHERE business_id = ?`, businessID)
	})
}

// OnHandAt reads a product's on-hand quantity at one ERP warehouse. A
// warehouseID of 0 reads the "Not assigned to a warehouse" location instead.
func OnHandAt(t *testing.T, db *sql.DB, businessID, productID, warehouseID int64) float64 {
	t.Helper()
	sourceTable, sourceID := "erp_warehouses", warehouseID
	if warehouseID == 0 {
		sourceTable = "native"
	}
	var onHand float64
	err := db.QueryRowContext(context.Background(), `
		SELECT COALESCE(SUM(sl.on_hand), 0)
		FROM stock_levels sl
		JOIN stock_locations l ON l.id = sl.location_id AND l.business_id = sl.business_id
		WHERE sl.business_id = ? AND sl.product_id = ? AND l.source_table = ? AND l.source_id = ?`,
		businessID, productID, sourceTable, sourceID,
	).Scan(&onHand)
	if err != nil {
		t.Fatalf("read on hand at warehouse %d: %v", warehouseID, err)
	}
	return onHand
}
