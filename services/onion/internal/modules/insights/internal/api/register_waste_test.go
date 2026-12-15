package api

import (
	"context"
	"database/sql"
	"math"
	"net/http"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/insights/internal/application"
	"github.com/voxire/onion/internal/testutil"
	insightsregisterv1 "github.com/voxire/voxie/gen/go/insights/register/v1"
)

func insertWasteProduct(t *testing.T, db *sql.DB, businessID int64, name, unit, curr, costPrice string) int64 {
	t.Helper()
	res, err := db.ExecContext(context.Background(), `
		INSERT INTO erp_products (owner_id, business_id, name, unit, cost_price, sale_price, currency, is_active, track_inventory)
		VALUES (?, ?, ?, ?, ?, 0.00, ?, 1, 1)`,
		businessID, businessID, name, unit, costPrice, curr,
	)
	if err != nil {
		t.Fatalf("insert erp_products: %v", err)
	}
	id, err := res.LastInsertId()
	if err != nil {
		t.Fatalf("product id: %v", err)
	}
	return id
}

func insertStockLocation(t *testing.T, db *sql.DB, businessID int64, kind, sourceTable string, sourceID int64, name string) int64 {
	t.Helper()
	res, err := db.ExecContext(context.Background(), `
		INSERT INTO stock_locations (owner_id, business_id, kind, source_table, source_id, name, is_default, is_active)
		VALUES (?, ?, ?, ?, ?, ?, 0, 1)`,
		businessID, businessID, kind, sourceTable, sourceID, name,
	)
	if err != nil {
		t.Fatalf("insert stock_locations: %v", err)
	}
	id, err := res.LastInsertId()
	if err != nil {
		t.Fatalf("stock location id: %v", err)
	}
	return id
}

func insertStockLedgerEntry(t *testing.T, db *sql.DB, businessID, stockLocID, productID int64, entryType, qtyChange string, createdAt time.Time) {
	t.Helper()
	_, err := db.ExecContext(context.Background(), `
		INSERT INTO stock_ledger (
			owner_id, business_id, location_id, product_id, entry_type,
			quantity_change, quantity_before, quantity_after, channel, created_at
		) VALUES (?, ?, ?, ?, ?, ?, 10.000, 10.000, 'pos', ?)`,
		businessID, businessID, stockLocID, productID, entryType, qtyChange, createdAt.UTC(),
	)
	if err != nil {
		t.Fatalf("insert stock_ledger: %v", err)
	}
}

func insertCostLayer(t *testing.T, db *sql.DB, businessID, productID, stockLocID int64, qtyRemaining, unitCost string, receivedAt time.Time) {
	t.Helper()
	_, err := db.ExecContext(context.Background(), `
		INSERT INTO inventory_cost_layers (
			owner_id, business_id, product_id, location_id,
			quantity_remaining, unit_cost, received_at, reference_type
		) VALUES (?, ?, ?, ?, ?, ?, ?, 'purchase')`,
		businessID, businessID, productID, stockLocID, qtyRemaining, unitCost, receivedAt.UTC(),
	)
	if err != nil {
		t.Fatalf("insert inventory_cost_layers: %v", err)
	}
}

func insertLegacyWasteMovement(t *testing.T, db *sql.DB, businessID, branchID, productID int64, movementType, qty string, createdAt time.Time) {
	t.Helper()
	_, err := db.ExecContext(context.Background(), `
		INSERT INTO pos_stock_movements (business_id, branch_id, product_id, type, quantity, created_at)
		VALUES (?, ?, ?, ?, ?, ?)`,
		businessID, branchID, productID, movementType, qty, createdAt.UTC(),
	)
	if err != nil {
		t.Fatalf("insert pos_stock_movements: %v", err)
	}
}

func cleanupWasteFixtures(t *testing.T, db *sql.DB, businessIDs ...int64) {
	t.Helper()
	t.Cleanup(func() {
		bg := context.Background()
		for _, bizID := range businessIDs {
			_, _ = db.ExecContext(bg, `DELETE FROM inventory_cost_layers WHERE business_id = ?`, bizID)
			_, _ = db.ExecContext(bg, `DELETE FROM stock_ledger WHERE business_id = ?`, bizID)
			_, _ = db.ExecContext(bg, `DELETE FROM stock_locations WHERE business_id = ?`, bizID)
			_, _ = db.ExecContext(bg, `DELETE FROM pos_stock_movements WHERE business_id = ?`, bizID)
			_, _ = db.ExecContext(bg, `DELETE FROM erp_products WHERE business_id = ?`, bizID)
		}
	})
}

func TestRegisterWasteCostTwoBusinessTenantIsolation(t *testing.T) {
	db := testutil.OpenDB(t)
	api := NewRegisterAPI(application.NewService(testRepository(db), testDashboardReaders(db)))

	a := seedRegisterInsightsTenant(t, db, "waste-iso-a", "USD", "UTC")
	b := seedRegisterInsightsTenant(t, db, "waste-iso-b", "EUR", "UTC")
	cleanupWasteFixtures(t, db, a.businessID, b.businessID)

	stockLocA := insertStockLocation(t, db, a.businessID, "pos_branch", "pos_locations", a.locationID, "Cafe A")
	stockLocB := insertStockLocation(t, db, b.businessID, "pos_branch", "pos_locations", b.locationID, "Bakery B")

	prodA := insertWasteProduct(t, db, a.businessID, "Espresso Beans", "kg", "USD", "10.00")
	prodB := insertWasteProduct(t, db, b.businessID, "Secret Biz B Flour", "kg", "EUR", "50.00")

	ts := time.Date(2026, 12, 10, 14, 0, 0, 0, time.UTC)
	insertCostLayer(t, db, a.businessID, prodA, stockLocA, "10.000000", "12.000000", ts.Add(-24*time.Hour))
	insertCostLayer(t, db, b.businessID, prodB, stockLocB, "10.000000", "55.000000", ts.Add(-24*time.Hour))

	insertStockLedgerEntry(t, db, a.businessID, stockLocA, prodA, "waste", "-2.000", ts)
	// Row referencing foreign product ID must never resolve Business B's product name or cost.
	insertStockLedgerEntry(t, db, a.businessID, stockLocA, prodB, "waste", "-1.000", ts)
	insertStockLedgerEntry(t, db, b.businessID, stockLocB, prodB, "waste", "-3.000", ts)

	ctxA := registerUserCtx(a.businessID, testutil.OwnerID, "insights:financial:view")
	ctxB := registerUserCtx(b.businessID, testutil.OwnerID, "insights:financial:view")

	repA, err := api.GetWasteCostReport(ctxA, &insightsregisterv1.GetWasteCostReportRequest{
		From: strPtr("2026-12-10"), To: strPtr("2026-12-10"), GroupBy: strPtr("product"),
	})
	if err != nil {
		t.Fatalf("report A: %v", err)
	}
	if repA.GetEntryCount() != 2 || len(repA.GetTotals()) != 1 || repA.GetTotals()[0].GetCurrency() != "USD" || repA.GetTotals()[0].GetAmount() != "24.00" {
		t.Fatalf("report A = entries %d totals %+v, want 2 entries USD 24.00", repA.GetEntryCount(), repA.GetTotals())
	}
	if repA.GetMissingCostEntryCount() != 1 {
		t.Fatalf("report A missing_cost_entry_count = %d, want 1", repA.GetMissingCostEntryCount())
	}
	for _, g := range repA.GetGroups() {
		if g.GetLabel() == "Secret Biz B Flour" {
			t.Fatalf("Business A leaked Business B product name: %+v", g)
		}
	}

	repB, err := api.GetWasteCostReport(ctxB, &insightsregisterv1.GetWasteCostReportRequest{
		From: strPtr("2026-12-10"), To: strPtr("2026-12-10"), GroupBy: strPtr("product"),
	})
	if err != nil {
		t.Fatalf("report B: %v", err)
	}
	if repB.GetEntryCount() != 1 || len(repB.GetTotals()) != 1 || repB.GetTotals()[0].GetCurrency() != "EUR" || repB.GetTotals()[0].GetAmount() != "165.00" {
		t.Fatalf("report B = entries %d totals %+v, want 1 entry EUR 165.00", repB.GetEntryCount(), repB.GetTotals())
	}

	// Foreign location_id is rejected with 404.
	_, err = api.GetWasteCostReport(ctxA, &insightsregisterv1.GetWasteCostReportRequest{
		From: strPtr("2026-12-10"), To: strPtr("2026-12-10"), LocationId: int64Ptr(b.locationID),
	})
	if insightsStatus(err) != http.StatusNotFound {
		t.Fatalf("foreign location_id status = %d (err=%v), want 404", insightsStatus(err), err)
	}
}

func TestRegisterWasteCostValuationGroupingsAndLegacy(t *testing.T) {
	db := testutil.OpenDB(t)
	api := NewRegisterAPI(application.NewService(testRepository(db), testDashboardReaders(db)))

	biz := seedRegisterInsightsTenant(t, db, "waste-rules", "USD", "UTC")
	cleanupWasteFixtures(t, db, biz.businessID)

	resLoc2, err := db.ExecContext(context.Background(), `
		INSERT INTO pos_locations (owner_id, business_id, name, is_active, timezone, currency)
		VALUES (?, ?, 'Salmiya Branch', 1, 'UTC', 'KWD')`,
		testutil.OwnerID, biz.businessID,
	)
	if err != nil {
		t.Fatalf("insert loc2: %v", err)
	}
	loc2ID, _ := resLoc2.LastInsertId()

	stockLoc1 := insertStockLocation(t, db, biz.businessID, "pos_branch", "pos_locations", biz.locationID, "Main Branch")
	stockLoc2 := insertStockLocation(t, db, biz.businessID, "pos_branch", "pos_locations", loc2ID, "Salmiya Branch")

	prodBeans := insertWasteProduct(t, db, biz.businessID, "Arabica Beans", "kg", "USD", "4.00")
	prodCardamom := insertWasteProduct(t, db, biz.businessID, "Green Cardamom", "kg", "KWD", "1.25")
	prodNapkins := insertWasteProduct(t, db, biz.businessID, "Paper Napkins", "pack", "USD", "0.00")

	ts := time.Date(2026, 12, 10, 15, 0, 0, 0, time.UTC)

	// Historical cost layers for Arabica Beans:
	// - 2 days prior: 4.00
	// - 1 day prior: 5.50 (should be selected!)
	// - 1 day AFTER waste: 9.00 (must NOT be selected!)
	insertCostLayer(t, db, biz.businessID, prodBeans, stockLoc1, "0.000000", "4.000000", ts.Add(-48*time.Hour))
	insertCostLayer(t, db, biz.businessID, prodBeans, stockLoc1, "3.000000", "5.500000", ts.Add(-24*time.Hour))
	insertCostLayer(t, db, biz.businessID, prodBeans, stockLoc1, "10.000000", "9.000000", ts.Add(24*time.Hour))

	// 1. stock_ledger waste for Arabica Beans at loc1: 2.5 kg * $5.50 = $13.75 (cost layer)
	insertStockLedgerEntry(t, db, biz.businessID, stockLoc1, prodBeans, "waste", "-2.500", ts)
	// 2. Non-waste sale entry at loc1 must be ignored!
	insertStockLedgerEntry(t, db, biz.businessID, stockLoc1, prodBeans, "sale", "-50.000", ts)
	// 3. stock_ledger waste for Green Cardamom at loc2: 1.5 kg * KWD 1.250 (product cost fallback, 3dp!) = KWD 1.875
	insertStockLedgerEntry(t, db, biz.businessID, stockLoc2, prodCardamom, "waste", "-1.500", ts)
	// 4. stock_ledger waste for Paper Napkins at loc1: 4 packs, no cost layer and cost_price = 0 -> missing cost!
	insertStockLedgerEntry(t, db, biz.businessID, stockLoc1, prodNapkins, "waste", "-4.000", ts)
	// 5. Legacy pos_stock_movements waste at loc2: 1.0 kg Arabica Beans -> falls back to business layer $5.50 = $5.50
	insertLegacyWasteMovement(t, db, biz.businessID, loc2ID, prodBeans, "waste", "1.000", ts)
	// 6. Legacy pos_stock_movements non-waste sale must be ignored!
	insertLegacyWasteMovement(t, db, biz.businessID, loc2ID, prodBeans, "sale", "99.000", ts)

	ctx := registerUserCtx(biz.businessID, testutil.OwnerID, "insights:financial:view")

	byProduct, err := api.GetWasteCostReport(ctx, &insightsregisterv1.GetWasteCostReportRequest{
		From: strPtr("2026-12-10"), To: strPtr("2026-12-10"), GroupBy: strPtr("product"),
	})
	if err != nil {
		t.Fatalf("by product report: %v", err)
	}
	if byProduct.GetEntryCount() != 4 || !byProduct.GetIsEstimated() {
		t.Fatalf("entry_count=%d is_estimated=%v, want 4/true", byProduct.GetEntryCount(), byProduct.GetIsEstimated())
	}
	if byProduct.GetCostLayerEntryCount() != 2 || byProduct.GetFallbackProductCostEntryCount() != 1 || byProduct.GetMissingCostEntryCount() != 1 {
		t.Fatalf("cost counts = layer:%d fallback:%d missing:%d, want 2/1/1",
			byProduct.GetCostLayerEntryCount(), byProduct.GetFallbackProductCostEntryCount(), byProduct.GetMissingCostEntryCount())
	}
	if len(byProduct.GetTotals()) != 2 {
		t.Fatalf("totals = %+v, want 2 currencies (KWD, USD)", byProduct.GetTotals())
	}
	// Sorted alphabetically: KWD then USD
	if byProduct.GetTotals()[0].GetCurrency() != "KWD" || byProduct.GetTotals()[0].GetAmount() != "1.875" || byProduct.GetTotals()[0].GetMinorUnits() != 3 {
		t.Fatalf("KWD total = %+v, want KWD 1.875 (3dp)", byProduct.GetTotals()[0])
	}
	if byProduct.GetTotals()[1].GetCurrency() != "USD" || byProduct.GetTotals()[1].GetAmount() != "19.25" || byProduct.GetTotals()[1].GetMinorUnits() != 2 {
		t.Fatalf("USD total = %+v, want USD 19.25 (2dp)", byProduct.GetTotals()[1])
	}
	if len(byProduct.GetGroups()) != 3 {
		t.Fatalf("product groups = %+v, want 3", byProduct.GetGroups())
	}
	// Arabica Beans: 2.5 + 1.0 = 3.5 kg, $19.25
	if byProduct.GetGroups()[0].GetLabel() != "Arabica Beans" || byProduct.GetGroups()[0].GetQuantity() != "3.5" || byProduct.GetGroups()[0].GetUnit() != "kg" {
		t.Fatalf("first group = %+v, want Arabica Beans 3.5 kg", byProduct.GetGroups()[0])
	}

	// Group by location
	byLocation, err := api.GetWasteCostReport(ctx, &insightsregisterv1.GetWasteCostReportRequest{
		From: strPtr("2026-12-10"), To: strPtr("2026-12-10"), GroupBy: strPtr("location"),
	})
	if err != nil {
		t.Fatalf("by location report: %v", err)
	}
	if len(byLocation.GetGroups()) != 2 {
		t.Fatalf("location groups = %+v, want 2", byLocation.GetGroups())
	}
	for _, g := range byLocation.GetGroups() {
		if g.Unit != nil || g.Quantity != nil {
			t.Fatalf("location group should not mix product units: %+v", g)
		}
	}

	// Location filter (loc2ID) returns only Green Cardamom (KWD 1.875) + legacy Arabica Beans (USD 5.50).
	loc2Rep, err := api.GetWasteCostReport(ctx, &insightsregisterv1.GetWasteCostReportRequest{
		From: strPtr("2026-12-10"), To: strPtr("2026-12-10"), LocationId: int64Ptr(loc2ID),
	})
	if err != nil {
		t.Fatalf("loc2 report: %v", err)
	}
	if loc2Rep.GetEntryCount() != 2 || len(loc2Rep.GetTotals()) != 2 {
		t.Fatalf("loc2 report = entries %d totals %+v, want 2 entries / 2 currencies", loc2Rep.GetEntryCount(), loc2Rep.GetTotals())
	}

	// Pagination overflow check + invalid group_by + feature gate 403.
	maxPage := int32(math.MaxInt32)
	limit := int32(2)
	overflowRep, err := api.GetWasteCostReport(ctx, &insightsregisterv1.GetWasteCostReportRequest{
		From: strPtr("2026-12-10"), To: strPtr("2026-12-10"), Page: &maxPage, Limit: &limit,
	})
	if err != nil || len(overflowRep.GetGroups()) != 0 {
		t.Fatalf("overflow page = err:%v groups:%+v, want nil / 0", err, overflowRep.GetGroups())
	}

	if _, err := api.GetWasteCostReport(ctx, &insightsregisterv1.GetWasteCostReportRequest{
		GroupBy: strPtr("invalid"),
	}); insightsStatus(err) != http.StatusBadRequest {
		t.Fatalf("invalid group_by status = %d, want 400", insightsStatus(err))
	}

	disabledAPI := NewRegisterAPI(application.NewService(testRepository(db), testDashboardReaders(db))).
		WithFeatureGate(func(_ context.Context, _, _ int64) bool { return false })
	if _, err := disabledAPI.GetWasteCostReport(ctx, &insightsregisterv1.GetWasteCostReportRequest{}); insightsStatus(err) != http.StatusForbidden {
		t.Fatalf("disabled feature gate status = %d, want 403", insightsStatus(err))
	}
}

func TestRegisterWasteCostFollowsBusinessBeirutTimezone(t *testing.T) {
	db := testutil.OpenDB(t)
	api := NewRegisterAPI(application.NewService(testRepository(db), testDashboardReaders(db)))

	biz := seedRegisterInsightsTenant(t, db, "waste-beirut", "USD", "Asia/Beirut")
	cleanupWasteFixtures(t, db, biz.businessID)
	ctx := registerUserCtx(biz.businessID, testutil.OwnerID, "insights:financial:view")

	stockLoc := insertStockLocation(t, db, biz.businessID, "pos_branch", "pos_locations", biz.locationID, "Hamra")
	prod := insertWasteProduct(t, db, biz.businessID, "Whole Milk", "L", "USD", "2.00")

	// 2026-12-11 22:05:00 UTC is 2026-12-12 00:05:00 Asia/Beirut (just after local midnight).
	wastedAt := time.Date(2026, 12, 11, 22, 5, 0, 0, time.UTC)
	insertStockLedgerEntry(t, db, biz.businessID, stockLoc, prod, "waste", "-3.000", wastedAt)

	dec11, err := api.GetWasteCostReport(ctx, &insightsregisterv1.GetWasteCostReportRequest{
		From: strPtr("2026-12-11"), To: strPtr("2026-12-11"),
	})
	if err != nil {
		t.Fatalf("dec 11: %v", err)
	}
	if dec11.GetEntryCount() != 0 {
		t.Fatalf("dec 11 entry_count = %d, want 0 (after Beirut midnight)", dec11.GetEntryCount())
	}

	dec12, err := api.GetWasteCostReport(ctx, &insightsregisterv1.GetWasteCostReportRequest{
		From: strPtr("2026-12-12"), To: strPtr("2026-12-12"),
	})
	if err != nil {
		t.Fatalf("dec 12: %v", err)
	}
	if dec12.GetEntryCount() != 1 || len(dec12.GetTotals()) != 1 || dec12.GetTotals()[0].GetAmount() != "6.00" {
		t.Fatalf("dec 12 = entries %d totals %+v, want 1 entry USD 6.00", dec12.GetEntryCount(), dec12.GetTotals())
	}
}
