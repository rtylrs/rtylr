package stock

import (
	"context"
	"errors"
	"fmt"
	"testing"
	"time"

	"github.com/voxire/onion/internal/testutil"
)

// SettingsDefaultLocationID trusts the ERP Settings default warehouse only when
// it is an active warehouse of the same business. Anything else keeps stock in
// the "Not assigned to a warehouse" location, as before.
func TestSettingsDefaultLocationID(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	business := testutil.BusinessID
	const secondary int64 = 2

	newWarehouse := func(t *testing.T, businessID int64, active bool) int64 {
		t.Helper()
		res, err := db.ExecContext(ctx,
			`INSERT INTO erp_warehouses (owner_id, business_id, name, is_active) VALUES (?, ?, ?, ?)`,
			businessID, businessID, fmt.Sprintf("default-location-test-%d", time.Now().UnixNano()), active)
		if err != nil {
			t.Fatalf("insert warehouse: %v", err)
		}
		id, err := res.LastInsertId()
		if err != nil {
			t.Fatalf("warehouse id: %v", err)
		}
		t.Cleanup(func() {
			_, _ = db.ExecContext(ctx, `DELETE FROM stock_locations WHERE business_id = ? AND source_table = 'erp_warehouses' AND source_id = ?`, businessID, id)
			_, _ = db.ExecContext(ctx, `DELETE FROM erp_warehouses WHERE id = ?`, id)
		})
		return id
	}
	resolve := func(t *testing.T) (sourceTable string, sourceID int64) {
		t.Helper()
		id, err := SettingsDefaultLocationID(ctx, db, business)
		if err != nil {
			t.Fatalf("SettingsDefaultLocationID: %v", err)
		}
		if err := db.QueryRowContext(ctx,
			`SELECT source_table, source_id FROM stock_locations WHERE id = ? AND business_id = ?`, id, business,
		).Scan(&sourceTable, &sourceID); err != nil {
			t.Fatalf("read location %d: %v", id, err)
		}
		return sourceTable, sourceID
	}

	t.Run("no settings row keeps stock unassigned", func(t *testing.T) {
		if table, _ := resolve(t); table != "native" {
			t.Errorf("location source = %s, want native", table)
		}
	})
	t.Run("a default warehouse of this business is used", func(t *testing.T) {
		testutil.SetDefaultWarehouse(t, db, business, secondary)
		if table, id := resolve(t); table != "erp_warehouses" || id != secondary {
			t.Errorf("location source = %s/%d, want erp_warehouses/%d", table, id, secondary)
		}
	})
	t.Run("another business's warehouse is never used", func(t *testing.T) {
		foreign := newWarehouse(t, business+900000, true)
		testutil.SetDefaultWarehouse(t, db, business, foreign)
		if table, _ := resolve(t); table != "native" {
			t.Errorf("location source = %s, want native", table)
		}
	})
	t.Run("an inactive warehouse is not used", func(t *testing.T) {
		inactive := newWarehouse(t, business, false)
		testutil.SetDefaultWarehouse(t, db, business, inactive)
		if table, _ := resolve(t); table != "native" {
			t.Errorf("location source = %s, want native", table)
		}
	})
	t.Run("a warehouse id that does not exist is not used", func(t *testing.T) {
		testutil.SetDefaultWarehouse(t, db, business, 999999999)
		if table, _ := resolve(t); table != "native" {
			t.Errorf("location source = %s, want native", table)
		}
	})
}

// Another business's warehouse reads as not found, so no caller can tell it
// exists or attribute stock to it.
func TestWarehouseLocationIDRefusesAnotherBusinessesWarehouseAsNotFound(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	other := testutil.BusinessID + 900000
	res, err := db.ExecContext(ctx,
		`INSERT INTO erp_warehouses (owner_id, business_id, name, is_active) VALUES (?, ?, 'Foreign warehouse', TRUE)`, other, other)
	if err != nil {
		t.Fatalf("insert warehouse: %v", err)
	}
	id, err := res.LastInsertId()
	if err != nil {
		t.Fatalf("warehouse id: %v", err)
	}
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM erp_warehouses WHERE id = ?`, id) })

	if _, err := WarehouseLocationID(ctx, db, testutil.BusinessID, id); !errors.Is(err, ErrWarehouseNotFound) {
		t.Fatalf("WarehouseLocationID error = %v, want ErrWarehouseNotFound", err)
	}
}
