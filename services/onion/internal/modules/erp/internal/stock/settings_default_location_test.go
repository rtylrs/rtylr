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

func TestPOSBranchWarehouseLocationIDPrecedence(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	const biz int64 = 994001
	const otherBiz int64 = 994002

	newWarehouse := func(businessID int64, name string, active bool) int64 {
		t.Helper()
		res, err := db.ExecContext(ctx,
			`INSERT INTO erp_warehouses (owner_id, business_id, name, is_active) VALUES (?, ?, ?, ?)`,
			businessID, businessID, name, active)
		if err != nil {
			t.Fatalf("insert warehouse %q: %v", name, err)
		}
		id, err := res.LastInsertId()
		if err != nil {
			t.Fatal(err)
		}
		t.Cleanup(func() {
			_, _ = db.ExecContext(ctx, `DELETE FROM stock_locations WHERE business_id = ? AND source_table = 'erp_warehouses' AND source_id = ?`, businessID, id)
			_, _ = db.ExecContext(ctx, `DELETE FROM erp_warehouses WHERE id = ?`, id)
		})
		return id
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, `DELETE FROM stock_locations WHERE business_id IN (?, ?)`, biz, otherBiz)
		_, _ = db.ExecContext(ctx, `DELETE FROM erp_business_settings WHERE business_id IN (?, ?)`, biz, otherBiz)
	})

	readLoc := func(locID int64) (sourceTable string, sourceID int64) {
		t.Helper()
		if err := db.QueryRowContext(ctx,
			`SELECT source_table, source_id FROM stock_locations WHERE id = ? AND business_id = ?`,
			locID, biz).Scan(&sourceTable, &sourceID); err != nil {
			t.Fatalf("read stock_location %d: %v", locID, err)
		}
		return sourceTable, sourceID
	}

	whSole := newWarehouse(biz, "Hamra Cafe", true)
	whForeign := newWarehouse(otherBiz, "Hamra Cafe", true)

	// Single active warehouse catches even an unmatched branch name.
	locID, err := POSBranchWarehouseLocationID(ctx, db, biz, 501, "Kiosk Counter", 0)
	if err != nil {
		t.Fatalf("single-warehouse fallback: %v", err)
	}
	if tbl, sid := readLoc(locID); tbl != "erp_warehouses" || sid != whSole {
		t.Fatalf("single-warehouse fallback = %s/%d, want erp_warehouses/%d", tbl, sid, whSole)
	}

	// Add a second active warehouse: name match picks the right cafe, unmatched falls back to pos_branch.
	whSecond := newWarehouse(biz, "Mar Mikhael Cafe", true)
	locID, err = POSBranchWarehouseLocationID(ctx, db, biz, 502, "  mar mikhael cafe ", 0)
	if err != nil {
		t.Fatalf("name match: %v", err)
	}
	if tbl, sid := readLoc(locID); tbl != "erp_warehouses" || sid != whSecond {
		t.Fatalf("name match = %s/%d, want erp_warehouses/%d", tbl, sid, whSecond)
	}

	// Unmatched branch with multiple warehouses and no settings default falls back to pos_locations.
	locID, err = POSBranchWarehouseLocationID(ctx, db, biz, 503, "Pop-up Cart", 0)
	if err != nil {
		t.Fatalf("multi-warehouse unmatched fallback: %v", err)
	}
	if tbl, sid := readLoc(locID); tbl != "pos_locations" || sid != 503 {
		t.Fatalf("multi-warehouse unmatched fallback = %s/%d, want pos_locations/503", tbl, sid)
	}

	// Explicit warehouse_id wins over name match.
	locID, err = POSBranchWarehouseLocationID(ctx, db, biz, 503, "Hamra Cafe", whSecond)
	if err != nil {
		t.Fatalf("explicit warehouse_id: %v", err)
	}
	if tbl, sid := readLoc(locID); tbl != "erp_warehouses" || sid != whSecond {
		t.Fatalf("explicit warehouse_id = %s/%d, want erp_warehouses/%d", tbl, sid, whSecond)
	}

	// Foreign explicit warehouse_id is refused with ErrWarehouseNotFound.
	if _, err := POSBranchWarehouseLocationID(ctx, db, biz, 503, "Hamra Cafe", whForeign); !errors.Is(err, ErrWarehouseNotFound) {
		t.Fatalf("foreign explicit warehouse_id error = %v, want ErrWarehouseNotFound", err)
	}

	// Inactive warehouse with matching name is ignored (falls back to pos_locations when multi-warehouse & no default).
	_ = newWarehouse(biz, "Closed Branch", false)
	locID, err = POSBranchWarehouseLocationID(ctx, db, biz, 505, "Closed Branch", 0)
	if err != nil {
		t.Fatalf("inactive warehouse name: %v", err)
	}
	if tbl, sid := readLoc(locID); tbl != "pos_locations" || sid != 505 {
		t.Fatalf("inactive warehouse name = %s/%d, want pos_locations/505", tbl, sid)
	}

	// Ambiguous duplicate active warehouse names do not guess; fall back to pos_locations when no default.
	_ = newWarehouse(biz, "Duplicate Cafe", true)
	_ = newWarehouse(biz, "Duplicate Cafe", true)
	locID, err = POSBranchWarehouseLocationID(ctx, db, biz, 506, "Duplicate Cafe", 0)
	if err != nil {
		t.Fatalf("ambiguous warehouse name: %v", err)
	}
	if tbl, sid := readLoc(locID); tbl != "pos_locations" || sid != 506 {
		t.Fatalf("ambiguous warehouse name = %s/%d, want pos_locations/506", tbl, sid)
	}

	// ERP Settings default warehouse routes unmatched branches when configured.
	testutil.SetDefaultWarehouse(t, db, biz, whSole)
	locID, err = POSBranchWarehouseLocationID(ctx, db, biz, 504, "Pop-up Cart", 0)
	if err != nil {
		t.Fatalf("settings default fallback: %v", err)
	}
	if tbl, sid := readLoc(locID); tbl != "erp_warehouses" || sid != whSole {
		t.Fatalf("settings default fallback = %s/%d, want erp_warehouses/%d", tbl, sid, whSole)
	}
}
