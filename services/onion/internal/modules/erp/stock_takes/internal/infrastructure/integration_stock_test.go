package infrastructure_test

import (
	"context"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/erp/stock_takes/internal/domain"
	"github.com/voxire/onion/internal/modules/erp/stock_takes/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

func TestListStockTakes_ScopedToOwner(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()

	_, err := repo.CreateStockTake(ctx, testutil.OwnerID, domain.StockTakeInput{
		Items: []domain.StockTakeItemInput{
			{ProductID: 5201, ExpectedQty: 1.0, CountedQty: 1.0},
		},
	})
	if err != nil {
		t.Fatalf("seed stock take: %v", err)
	}

	other, _, err := repo.ListStockTakes(ctx, testutil.OwnerID+9999, 50, 0)
	if err != nil {
		t.Fatalf("ListStockTakes(other owner): %v", err)
	}
	for _, st := range other {
		if st.OwnerID == testutil.OwnerID {
			t.Errorf("other-owner list contains ownerID=%d record", testutil.OwnerID)
		}
	}
}

func TestCreateStockTake_WithNotes_NotesPersisted(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()

	wantNotes := "quarterly count"
	id, err := repo.CreateStockTake(ctx, testutil.OwnerID, domain.StockTakeInput{
		Notes: wantNotes,
		Items: []domain.StockTakeItemInput{
			{ProductID: 5201, ExpectedQty: 10.0, CountedQty: 9.0},
		},
	})
	if err != nil {
		t.Fatalf("CreateStockTake: %v", err)
	}

	takes, _, err := repo.ListStockTakes(ctx, testutil.OwnerID, 100, 0)
	if err != nil {
		t.Fatalf("ListStockTakes: %v", err)
	}
	for _, st := range takes {
		if st.ID == id {
			if st.Notes != wantNotes {
				t.Errorf("Notes mismatch: got %q, want %q", st.Notes, wantNotes)
			}
			return
		}
	}
	t.Fatalf("stock take id=%d not found", id)
}

func TestUpdateStockTake_StatusToCompleted(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()

	id, err := repo.CreateStockTake(ctx, testutil.OwnerID, domain.StockTakeInput{
		Items: []domain.StockTakeItemInput{
			{ProductID: 5201, ExpectedQty: 5.0, CountedQty: 5.0},
		},
	})
	if err != nil {
		t.Fatalf("seed stock take: %v", err)
	}

	err = repo.UpdateStockTake(ctx, testutil.OwnerID, domain.StockTakeUpdateInput{
		ID:     id,
		Status: domain.StockTakeStatusCompleted,
		Notes:  "completed run",
		Items: []domain.StockTakeItemInput{
			{ProductID: 5201, CountedQty: 5},
		},
	})
	if err != nil {
		t.Fatalf("UpdateStockTake to completed: %v", err)
	}

	takes, _, err := repo.ListStockTakes(ctx, testutil.OwnerID, 100, 0)
	if err != nil {
		t.Fatalf("ListStockTakes: %v", err)
	}
	for _, st := range takes {
		if st.ID == id {
			if st.Status != domain.StockTakeStatusCompleted {
				t.Errorf("expected status completed, got %s", st.Status)
			}
			return
		}
	}
	t.Fatalf("stock take id=%d not found after update", id)
}

func TestUpdateStockTake_CompletedUsesSelectedWarehouse(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()

	warehouseName := fmt.Sprintf("Stock take warehouse %d", time.Now().UnixNano())
	result, err := db.ExecContext(ctx, `
		INSERT INTO erp_warehouses (owner_id, business_id, name, capacity, is_default, is_active)
		VALUES (?, ?, ?, 0, FALSE, TRUE)
	`, testutil.OwnerID, testutil.OwnerID, warehouseName)
	if err != nil {
		t.Fatalf("create warehouse: %v", err)
	}
	warehouseID, err := result.LastInsertId()
	if err != nil {
		t.Fatalf("get warehouse id: %v", err)
	}

	var stockTakeID int64
	t.Cleanup(func() {
		if stockTakeID != 0 {
			_, _ = db.ExecContext(ctx, "DELETE FROM erp_inventory_transactions WHERE reference_type = 'stock_take' AND reference_id = ?", stockTakeID)
			_, _ = db.ExecContext(ctx, "DELETE FROM stock_ledger WHERE reference_type = 'stock_take' AND reference_id = ?", stockTakeID)
			_, _ = db.ExecContext(ctx, "DELETE FROM erp_stock_take_items WHERE stock_take_id = ?", stockTakeID)
			_, _ = db.ExecContext(ctx, "DELETE FROM erp_stock_takes WHERE id = ? AND business_id = ?", stockTakeID, testutil.OwnerID)
		}
		_, _ = db.ExecContext(ctx, `
			DELETE sl FROM stock_levels sl
			JOIN stock_locations l ON l.id = sl.location_id
			WHERE l.source_table = 'erp_warehouses' AND l.source_id = ? AND l.owner_id = ?
		`, warehouseID, testutil.OwnerID)
		_, _ = db.ExecContext(ctx, "DELETE FROM stock_locations WHERE source_table = 'erp_warehouses' AND source_id = ? AND owner_id = ?", warehouseID, testutil.OwnerID)
		_, _ = db.ExecContext(ctx, "DELETE FROM erp_warehouses WHERE id = ? AND business_id = ?", warehouseID, testutil.OwnerID)
	})

	stockTakeID, err = repo.CreateStockTake(ctx, testutil.OwnerID, domain.StockTakeInput{
		WarehouseID: warehouseID,
		Items: []domain.StockTakeItemInput{
			{ProductID: 5201, ExpectedQty: 999, CountedQty: 0},
		},
	})
	if err != nil {
		t.Fatalf("create warehouse stock take: %v", err)
	}
	var snapshottedExpected string
	if err := db.QueryRowContext(ctx, `
		SELECT expected_qty FROM erp_stock_take_items
		WHERE stock_take_id = ? AND product_id = ?`, stockTakeID, 5201).Scan(&snapshottedExpected); err != nil {
		t.Fatalf("read warehouse-scoped expected quantity: %v", err)
	}
	if snapshottedExpected != "0" && snapshottedExpected != "0.000" {
		t.Fatalf("warehouse-scoped expected quantity = %q, want zero", snapshottedExpected)
	}

	if err := repo.UpdateStockTake(ctx, testutil.OwnerID, domain.StockTakeUpdateInput{
		ID:     stockTakeID,
		Status: domain.StockTakeStatusCompleted,
		Items: []domain.StockTakeItemInput{
			{ProductID: 5201, CountedQty: 0},
		},
	}); err != nil {
		t.Fatalf("complete warehouse stock take: %v", err)
	}

	var onHand string
	err = db.QueryRowContext(ctx, `
		SELECT sl.on_hand
		FROM stock_levels sl
		JOIN stock_locations l ON l.id = sl.location_id
		WHERE sl.owner_id = ? AND sl.product_id = ?
		  AND l.owner_id = ? AND l.source_table = 'erp_warehouses' AND l.source_id = ?
	`, testutil.OwnerID, 5201, testutil.OwnerID, warehouseID).Scan(&onHand)
	if err != nil {
		t.Fatalf("selected warehouse stock level: %v", err)
	}
	if onHand != "0" && onHand != "0.000" {
		t.Fatalf("selected warehouse on-hand = %q, want zero", onHand)
	}
}

func TestUpdateStockTake_NotesPersisted(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()

	id, err := repo.CreateStockTake(ctx, testutil.OwnerID, domain.StockTakeInput{
		Notes: "initial note",
		Items: []domain.StockTakeItemInput{
			{ProductID: 5201, ExpectedQty: 2.0, CountedQty: 2.0},
		},
	})
	if err != nil {
		t.Fatalf("seed stock take: %v", err)
	}

	wantNotes := "updated note"
	err = repo.UpdateStockTake(ctx, testutil.OwnerID, domain.StockTakeUpdateInput{
		ID:     id,
		Status: domain.StockTakeStatusInProgress,
		Notes:  wantNotes,
	})
	if err != nil {
		t.Fatalf("UpdateStockTake: %v", err)
	}

	takes, _, err := repo.ListStockTakes(ctx, testutil.OwnerID, 100, 0)
	if err != nil {
		t.Fatalf("ListStockTakes: %v", err)
	}
	for _, st := range takes {
		if st.ID == id {
			if st.Notes != wantNotes {
				t.Errorf("Notes mismatch: got %q, want %q", st.Notes, wantNotes)
			}
			return
		}
	}
	t.Fatalf("stock take id=%d not found", id)
}

func TestListStockTakes_LimitOnePaginates(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()

	for i := 0; i < 2; i++ {
		_, err := repo.CreateStockTake(ctx, testutil.OwnerID, domain.StockTakeInput{
			Items: []domain.StockTakeItemInput{
				{ProductID: 5201, ExpectedQty: 1.0, CountedQty: 1.0},
			},
		})
		if err != nil {
			t.Fatalf("seed[%d]: %v", i, err)
		}
	}

	takes, _, err := repo.ListStockTakes(ctx, testutil.OwnerID, 1, 0)
	if err != nil {
		t.Fatalf("ListStockTakes limit=1: %v", err)
	}
	if len(takes) > 1 {
		t.Errorf("expected at most 1 result with limit=1, got %d", len(takes))
	}
}

func TestListStockTakes_HasMoreFlagWithLimitOne(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()

	for i := 0; i < 2; i++ {
		_, err := repo.CreateStockTake(ctx, testutil.OwnerID, domain.StockTakeInput{
			Items: []domain.StockTakeItemInput{
				{ProductID: 5201, ExpectedQty: 1.0, CountedQty: 1.0},
			},
		})
		if err != nil {
			t.Fatalf("seed[%d]: %v", i, err)
		}
	}

	_, hasMore, err := repo.ListStockTakes(ctx, testutil.OwnerID, 1, 0)
	if err != nil {
		t.Fatalf("ListStockTakes: %v", err)
	}
	if !hasMore {
		t.Error("expected hasMore=true when more than 1 record exists and limit=1")
	}
}

func TestCreateAndCompleteStockTake_LegacyNullableMigrationMissingAndNegativeStock(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()

	// Seed two products: one with no per-warehouse stock_levels row, one with negative stock.
	suffix := time.Now().UnixNano()
	resA, err := db.ExecContext(ctx, `
		INSERT INTO erp_products (owner_id, business_id, name, sku, sale_price, cost_price, stock_quantity)
		VALUES (?, ?, ?, ?, 5.00, 2.00, 0)
	`, testutil.OwnerID, testutil.OwnerID, "Missing Row Product", fmt.Sprintf("ST-MISS-%d", suffix))
	if err != nil {
		t.Fatalf("seed product A: %v", err)
	}
	productA, _ := resA.LastInsertId()

	resB, err := db.ExecContext(ctx, `
		INSERT INTO erp_products (owner_id, business_id, name, sku, sale_price, cost_price, stock_quantity)
		VALUES (?, ?, ?, ?, 6.00, 2.50, -2)
	`, testutil.OwnerID, testutil.OwnerID, "Negative Stock Product", fmt.Sprintf("ST-NEG-%d", suffix))
	if err != nil {
		t.Fatalf("seed product B: %v", err)
	}
	productB, _ := resB.LastInsertId()

	// Warehouse 1: nullable is_active = NULL.
	resWh1, err := db.ExecContext(ctx, `
		INSERT INTO erp_warehouses (owner_id, business_id, name, capacity, is_default, is_active)
		VALUES (?, ?, ?, 0, FALSE, NULL)
	`, testutil.OwnerID, testutil.OwnerID, fmt.Sprintf("NullActive WH %d", suffix))
	if err != nil {
		t.Fatalf("seed warehouse 1: %v", err)
	}
	warehouse1, _ := resWh1.LastInsertId()

	// Warehouse 2: pre-existing legacy stock_locations row with business_id = 0.
	resWh2, err := db.ExecContext(ctx, `
		INSERT INTO erp_warehouses (owner_id, business_id, name, capacity, is_default, is_active)
		VALUES (?, ?, ?, 0, FALSE, TRUE)
	`, testutil.OwnerID, testutil.OwnerID, fmt.Sprintf("LegacyLoc WH %d", suffix))
	if err != nil {
		t.Fatalf("seed warehouse 2: %v", err)
	}
	warehouse2, _ := resWh2.LastInsertId()

	resLoc2, err := db.ExecContext(ctx, `
		INSERT INTO stock_locations (owner_id, business_id, kind, source_table, source_id, name, is_default, is_active)
		VALUES (?, 0, 'warehouse', 'erp_warehouses', ?, 'LegacyLoc', FALSE, TRUE)
	`, testutil.OwnerID, warehouse2)
	if err != nil {
		t.Fatalf("seed legacy stock_location: %v", err)
	}
	loc2, _ := resLoc2.LastInsertId()

	// Seed negative stock_levels row (with legacy business_id = 0) for product B at warehouse 2.
	if _, err := db.ExecContext(ctx, `
		INSERT INTO stock_levels (owner_id, business_id, location_id, product_id, on_hand)
		VALUES (?, 0, ?, ?, -2.000)
	`, testutil.OwnerID, loc2, productB); err != nil {
		t.Fatalf("seed negative stock level: %v", err)
	}

	var createdIDs []int64
	t.Cleanup(func() {
		// Always restore nullable schema even if assertions fail mid-test.
		_, _ = db.ExecContext(ctx, `
			ALTER TABLE erp_stock_take_items
			MODIFY counted_qty DECIMAL(10,3) NULL DEFAULT NULL,
			MODIFY variance DECIMAL(10,3) NULL DEFAULT NULL
		`)
		for _, id := range createdIDs {
			_, _ = db.ExecContext(ctx, "DELETE FROM erp_inventory_transactions WHERE reference_type = 'stock_take' AND reference_id = ?", id)
			_, _ = db.ExecContext(ctx, "DELETE FROM stock_ledger WHERE reference_type = 'stock_take' AND reference_id = ?", id)
			_, _ = db.ExecContext(ctx, "DELETE FROM inventory_cost_layers WHERE reference_type = 'stock_take' AND reference_id = ?", id)
			_, _ = db.ExecContext(ctx, "DELETE FROM erp_stock_take_items WHERE stock_take_id = ?", id)
			_, _ = db.ExecContext(ctx, "DELETE FROM erp_stock_takes WHERE id = ?", id)
		}
		_, _ = db.ExecContext(ctx, "DELETE FROM stock_levels WHERE product_id IN (?, ?)", productA, productB)
		_, _ = db.ExecContext(ctx, "DELETE FROM stock_locations WHERE source_table = 'erp_warehouses' AND source_id IN (?, ?)", warehouse1, warehouse2)
		_, _ = db.ExecContext(ctx, "DELETE FROM erp_warehouses WHERE id IN (?, ?)", warehouse1, warehouse2)
		_, _ = db.ExecContext(ctx, "DELETE FROM erp_products WHERE id IN (?, ?)", productA, productB)
	})

	// 1. Simulate legacy production schema (counted_qty/variance NOT NULL): CreateStockTake must fail.
	if _, err := db.ExecContext(ctx, `
		UPDATE erp_stock_take_items SET counted_qty = 0 WHERE counted_qty IS NULL
	`); err != nil {
		t.Fatalf("prep non-null counted_qty: %v", err)
	}
	if _, err := db.ExecContext(ctx, `
		UPDATE erp_stock_take_items SET variance = 0 WHERE variance IS NULL
	`); err != nil {
		t.Fatalf("prep non-null variance: %v", err)
	}
	if _, err := db.ExecContext(ctx, `
		ALTER TABLE erp_stock_take_items
		MODIFY counted_qty DECIMAL(10,3) NOT NULL DEFAULT '0.000',
		MODIFY variance DECIMAL(10,3) NOT NULL DEFAULT '0.000'
	`); err != nil {
		t.Fatalf("simulate legacy NOT NULL schema: %v", err)
	}
	if _, err := repo.CreateStockTake(ctx, testutil.OwnerID, domain.StockTakeInput{
		WarehouseID: warehouse1,
		Items:       []domain.StockTakeItemInput{{ProductID: productA, ExpectedQty: 0}},
	}); err == nil {
		t.Fatal("expected CreateStockTake to fail when erp_stock_take_items.counted_qty is NOT NULL")
	}

	// 2. Apply migration twice to prove it fixes legacy NOT NULL columns and is idempotent.
	migPath := filepath.Join("..", "..", "..", "sql", "migration_20261209_stock_take_nullable_counts.sql")
	rawSQL, err := os.ReadFile(migPath)
	if err != nil {
		t.Fatalf("read migration: %v", err)
	}
	for run := 1; run <= 2; run++ {
		for _, stmt := range strings.Split(string(rawSQL), ";") {
			trimmed := strings.TrimSpace(stmt)
			if trimmed == "" {
				continue
			}
			if _, err := db.ExecContext(ctx, trimmed); err != nil {
				t.Fatalf("migration run %d failed on %q: %v", run, trimmed, err)
			}
		}
	}

	// 3. Create stock take on warehouse 1 (NULL is_active) with missing stock_levels row.
	st1, err := repo.CreateStockTake(ctx, testutil.OwnerID, domain.StockTakeInput{
		WarehouseID: warehouse1,
		Notes:       "warehouse with null is_active",
		Items:       []domain.StockTakeItemInput{{ProductID: productA, ExpectedQty: 0}},
	})
	if err != nil {
		t.Fatalf("CreateStockTake(warehouse1): %v", err)
	}
	createdIDs = append(createdIDs, st1)

	// 4. Create & complete stock take on warehouse 2 (legacy business_id=0 location + missing row + negative stock).
	st2, err := repo.CreateStockTake(ctx, testutil.OwnerID, domain.StockTakeInput{
		WarehouseID: warehouse2,
		Notes:       "opening count",
		Items: []domain.StockTakeItemInput{
			{ProductID: productA, ExpectedQty: 0},
			{ProductID: productB, ExpectedQty: 0},
		},
	})
	if err != nil {
		t.Fatalf("CreateStockTake(warehouse2): %v", err)
	}
	createdIDs = append(createdIDs, st2)

	if err := repo.UpdateStockTake(ctx, testutil.OwnerID, domain.StockTakeUpdateInput{
		ID:     st2,
		Status: domain.StockTakeStatusCompleted,
		Notes:  "opening count done",
		Items: []domain.StockTakeItemInput{
			{ProductID: productA, ExpectedQty: 0, CountedQty: 50},
			{ProductID: productB, ExpectedQty: 0, CountedQty: 48},
		},
	}); err != nil {
		t.Fatalf("UpdateStockTake(completed): %v", err)
	}

	// Verify both products now have their counted on_hand quantities at warehouse 2.
	for productID, want := range map[int64]string{productA: "50.000", productB: "48.000"} {
		var got string
		if err := db.QueryRowContext(ctx, `
			SELECT on_hand FROM stock_levels
			WHERE owner_id = ? AND business_id = ? AND location_id = ? AND product_id = ?
		`, testutil.OwnerID, testutil.OwnerID, loc2, productID).Scan(&got); err != nil {
			t.Fatalf("read stock_levels(product=%d): %v", productID, err)
		}
		if got != want {
			t.Fatalf("stock_levels(product=%d) on_hand = %q, want %q", productID, got, want)
		}
	}
}
