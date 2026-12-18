package infrastructure

import (
	"context"
	"database/sql"
	"strconv"
	"strings"
	"time"

	erpcontract "github.com/voxire/onion/internal/contracts/erp"
	"github.com/voxire/onion/internal/modules/erp/internal/stock"
	"github.com/voxire/onion/internal/platform/currency"
)

const insightsStockLocationsSQL = `
SELECT
	id,
	source_table,
	source_id,
	COALESCE(name, '') AS name
FROM stock_locations
WHERE business_id = ?
ORDER BY id ASC`

const insightsStockLedgerWasteBaseSQL = `
SELECT
	l.location_id,
	l.product_id,
	CAST(ABS(l.quantity_change) AS CHAR) AS quantity_str,
	COALESCE(l.reference_type, '') AS reference_type,
	COALESCE(l.reference_id, 0) AS reference_id,
	l.created_at
FROM stock_ledger l
WHERE l.business_id = ?
  AND l.entry_type = 'waste'
  AND l.created_at >= ?
  AND l.created_at < ?`

// InsightsWasteReader serves read-only ERP waste ledger, stock location,
// product catalog, and cost layer queries to Insights.
type InsightsWasteReader struct {
	pool *sql.DB
}

func NewInsightsWasteReader(db *sql.DB) *InsightsWasteReader {
	return &InsightsWasteReader{pool: db}
}

type stockLocationRow struct {
	id          int64
	sourceTable string
	sourceID    int64
	name        string
}

type ledgerWasteRow struct {
	stockLocationID     int64
	productID           int64
	quantityThousandths int64
	referenceType       string
	referenceID         int64
	createdAt           time.Time
}

type productCostMeta struct {
	name           string
	unit           string
	currency       string
	costPriceMicro int64
}

type costLayerMeta struct {
	locationID     int64
	unitCostMicros int64
	receivedAt     time.Time
}

func (r *InsightsWasteReader) InsightsWasteEntries(
	ctx context.Context,
	businessID int64,
	from, to time.Time,
	posLocations []erpcontract.RegisterPOSLocationInput,
	filterLocationID *int64,
	legacyRows []erpcontract.RegisterLegacyWasteInput,
	defaultCurrency string,
) ([]erpcontract.RegisterWasteRow, error) {
	defaultCurr := currency.Normalize(defaultCurrency)
	if defaultCurr == "" {
		defaultCurr = "USD"
	}

	tx, err := r.pool.BeginTx(ctx, &sql.TxOptions{
		Isolation: sql.LevelRepeatableRead,
		ReadOnly:  true,
	})
	if err != nil {
		return nil, err
	}
	defer func() { _ = tx.Rollback() }()

	// 1. Read business stock_locations to map ledger location_id back to POS branches/warehouses.
	stockLocs, err := readStockLocationsTx(ctx, tx, businessID)
	if err != nil {
		return nil, err
	}

	posLocByID := make(map[int64]erpcontract.RegisterPOSLocationInput, len(posLocations))
	posLocsByWarehouse := make(map[int64][]erpcontract.RegisterPOSLocationInput)
	for _, pl := range posLocations {
		posLocByID[pl.ID] = pl
		if pl.WarehouseID > 0 {
			posLocsByWarehouse[pl.WarehouseID] = append(posLocsByWarehouse[pl.WarehouseID], pl)
		}
	}

	// Resolve allowed stock_location IDs when filtering by a specific POS location.
	var allowedStockLocs map[int64]struct{}
	if filterLocationID != nil && *filterLocationID > 0 {
		allowedStockLocs = make(map[int64]struct{})
		for _, sl := range stockLocs {
			if sl.sourceTable == "pos_locations" && sl.sourceID == *filterLocationID {
				allowedStockLocs[sl.id] = struct{}{}
			}
		}
		if pl, ok := posLocByID[*filterLocationID]; ok {
			whStockLocID, err := stock.LookupPOSBranchWarehouseLocationID(
				ctx, tx, businessID, pl.ID, pl.Name, pl.WarehouseID,
			)
			if err != nil {
				return nil, err
			}
			if whStockLocID > 0 {
				allowedStockLocs[whStockLocID] = struct{}{}
			}
		}
	}

	// 2. Read waste rows from stock_ledger in the UTC range.
	ledgerRows, err := readLedgerWasteTx(ctx, tx, businessID, from.UTC(), to.UTC(), allowedStockLocs)
	if err != nil {
		return nil, err
	}

	// Collect all distinct product IDs from both stock_ledger and legacy pos_stock_movements.
	productIDSet := make(map[int64]struct{})
	for _, row := range ledgerRows {
		if row.productID > 0 {
			productIDSet[row.productID] = struct{}{}
		}
	}
	for _, row := range legacyRows {
		if row.ProductID > 0 {
			productIDSet[row.ProductID] = struct{}{}
		}
	}
	productIDs := make([]int64, 0, len(productIDSet))
	for id := range productIDSet {
		productIDs = append(productIDs, id)
	}

	// 3. Load tenant-scoped product metadata and historical cost layers.
	products, err := readProductsCostMetaTx(ctx, tx, businessID, productIDs)
	if err != nil {
		return nil, err
	}
	layersByProduct, err := readCostLayersTx(ctx, tx, businessID, productIDs)
	if err != nil {
		return nil, err
	}

	// Resolve each POS branch's preferred stock_location_id using the same
	// warehouse precedence as live POS stock routing (LookupPOSBranchWarehouseLocationID).
	legacyBranchStockLoc := make(map[int64]int64, len(posLocations))
	legacyBranchAltStockLoc := make(map[int64]int64, len(posLocations))
	for _, pl := range posLocations {
		whLocID, err := stock.LookupPOSBranchWarehouseLocationID(ctx, tx, businessID, pl.ID, pl.Name, pl.WarehouseID)
		if err != nil {
			return nil, err
		}
		if whLocID > 0 {
			legacyBranchStockLoc[pl.ID] = whLocID
		}
		for _, sl := range stockLocs {
			if sl.sourceTable == "pos_locations" && sl.sourceID == pl.ID {
				legacyBranchAltStockLoc[pl.ID] = sl.id
				if legacyBranchStockLoc[pl.ID] == 0 {
					legacyBranchStockLoc[pl.ID] = sl.id
				}
				break
			}
		}
	}

	// Build dedupe indices from stock_ledger waste rows so a legacy
	// pos_stock_movements row is never double-counted if the same event was
	// also recorded in stock_ledger.
	type wasteEventSig struct {
		stockLocID int64
		productID  int64
		qty        int64
		unixSec    int64
	}
	ledgerMovementRefIDs := make(map[int64]struct{})
	ledgerSigCounts := make(map[wasteEventSig]int)
	for _, lr := range ledgerRows {
		if lr.referenceType == "pos_stock_movement" && lr.referenceID > 0 {
			ledgerMovementRefIDs[lr.referenceID] = struct{}{}
		}
		sig := wasteEventSig{
			stockLocID: lr.stockLocationID,
			productID:  lr.productID,
			qty:        lr.quantityThousandths,
			unixSec:    lr.createdAt.UTC().Unix(),
		}
		ledgerSigCounts[sig]++
	}

	out := make([]erpcontract.RegisterWasteRow, 0, len(ledgerRows)+len(legacyRows))

	for _, lr := range ledgerRows {
		locKey, locName := resolveStockLocationDisplay(lr.stockLocationID, stockLocs, posLocByID, posLocsByWarehouse)
		out = append(out, buildWasteRow(
			lr.productID,
			lr.stockLocationID,
			locKey,
			locName,
			lr.quantityThousandths,
			lr.createdAt,
			products,
			layersByProduct,
			defaultCurr,
		))
	}

	for _, leg := range legacyRows {
		if leg.ID > 0 {
			if _, dupRef := ledgerMovementRefIDs[leg.ID]; dupRef {
				continue
			}
		}
		prefStockLoc := legacyBranchStockLoc[leg.BranchID]
		altStockLoc := legacyBranchAltStockLoc[leg.BranchID]
		dupMatched := false
		for _, candidateLoc := range []int64{prefStockLoc, altStockLoc} {
			if candidateLoc <= 0 {
				continue
			}
			sig := wasteEventSig{
				stockLocID: candidateLoc,
				productID:  leg.ProductID,
				qty:        leg.QuantityThousandths,
				unixSec:    leg.CreatedAt.UTC().Unix(),
			}
			if ledgerSigCounts[sig] > 0 {
				ledgerSigCounts[sig]--
				dupMatched = true
				break
			}
		}
		if dupMatched {
			continue
		}

		locKey, locName := "", ""
		if pl, ok := posLocByID[leg.BranchID]; ok && leg.BranchID > 0 && pl.Name != "" {
			locKey = "pos:" + strconv.FormatInt(pl.ID, 10)
			locName = pl.Name
		} else if leg.BranchID > 0 && strings.TrimSpace(leg.BranchName) != "" {
			locKey = "pos:" + strconv.FormatInt(leg.BranchID, 10)
			locName = strings.TrimSpace(leg.BranchName)
		}
		out = append(out, buildWasteRow(
			leg.ProductID,
			prefStockLoc,
			locKey,
			locName,
			leg.QuantityThousandths,
			leg.CreatedAt,
			products,
			layersByProduct,
			defaultCurr,
		))
	}

	return out, nil
}

func buildWasteRow(
	productID, stockLocationID int64,
	locKey, locName string,
	qtyThousandths int64,
	createdAt time.Time,
	products map[int64]productCostMeta,
	layersByProduct map[int64][]costLayerMeta,
	defaultCurr string,
) erpcontract.RegisterWasteRow {
	prod, hasProd := products[productID]
	prodName, prodUnit := "", ""
	curr := defaultCurr
	if hasProd {
		prodName = prod.name
		prodUnit = prod.unit
		if prod.currency != "" {
			curr = prod.currency
		}
	}

	unitCostMicros, basis := resolveUnitCost(productID, stockLocationID, createdAt, prod, hasProd, layersByProduct)

	return erpcontract.RegisterWasteRow{
		ProductID:           productID,
		ProductName:         prodName,
		ProductUnit:         prodUnit,
		LocationKey:         locKey,
		LocationName:        locName,
		QuantityThousandths: qtyThousandths,
		Currency:            curr,
		UnitCostMicros:      unitCostMicros,
		CostBasis:           basis,
	}
}

func resolveUnitCost(
	productID, stockLocationID int64,
	createdAt time.Time,
	prod productCostMeta,
	hasProd bool,
	layersByProduct map[int64][]costLayerMeta,
) (int64, erpcontract.WasteCostBasis) {
	if layers := layersByProduct[productID]; len(layers) > 0 {
		// Layers are sorted by received_at DESC, id DESC.
		if stockLocationID > 0 {
			for _, layer := range layers {
				if layer.locationID == stockLocationID && !layer.receivedAt.After(createdAt) && layer.unitCostMicros > 0 {
					return layer.unitCostMicros, erpcontract.WasteCostBasisCostLayer
				}
			}
		}
		for _, layer := range layers {
			if !layer.receivedAt.After(createdAt) && layer.unitCostMicros > 0 {
				return layer.unitCostMicros, erpcontract.WasteCostBasisCostLayer
			}
		}
	}
	if hasProd && prod.costPriceMicro > 0 {
		return prod.costPriceMicro, erpcontract.WasteCostBasisProductCost
	}
	return 0, erpcontract.WasteCostBasisMissing
}

func resolveStockLocationDisplay(
	stockLocID int64,
	stockLocs map[int64]stockLocationRow,
	posLocByID map[int64]erpcontract.RegisterPOSLocationInput,
	posLocsByWarehouse map[int64][]erpcontract.RegisterPOSLocationInput,
) (key, name string) {
	sl, ok := stockLocs[stockLocID]
	if !ok {
		return "", ""
	}
	if sl.sourceTable == "pos_locations" && sl.sourceID > 0 {
		if pl, found := posLocByID[sl.sourceID]; found && pl.Name != "" {
			return "pos:" + strconv.FormatInt(pl.ID, 10), pl.Name
		}
	}
	if sl.sourceTable == "erp_warehouses" && sl.sourceID > 0 {
		if linked := posLocsByWarehouse[sl.sourceID]; len(linked) == 1 && linked[0].Name != "" {
			return "pos:" + strconv.FormatInt(linked[0].ID, 10), linked[0].Name
		}
	}
	if sl.name != "" {
		return "stock:" + strconv.FormatInt(sl.id, 10), sl.name
	}
	return "", ""
}

func readStockLocationsTx(ctx context.Context, tx *sql.Tx, businessID int64) (map[int64]stockLocationRow, error) {
	rows, err := tx.QueryContext(ctx, insightsStockLocationsSQL, businessID)
	if err != nil {
		return nil, err
	}
	out := make(map[int64]stockLocationRow)
	for rows.Next() {
		var sl stockLocationRow
		if err := rows.Scan(&sl.id, &sl.sourceTable, &sl.sourceID, &sl.name); err != nil {
			_ = rows.Close()
			return nil, err
		}
		sl.name = strings.TrimSpace(sl.name)
		out[sl.id] = sl
	}
	if err := rows.Err(); err != nil {
		_ = rows.Close()
		return nil, err
	}
	return out, rows.Close()
}

func readLedgerWasteTx(
	ctx context.Context,
	tx *sql.Tx,
	businessID int64,
	fromUTC, toUTC time.Time,
	allowedStockLocs map[int64]struct{},
) ([]ledgerWasteRow, error) {
	query := insightsStockLedgerWasteBaseSQL
	args := []any{businessID, fromUTC, toUTC}
	if allowedStockLocs != nil {
		if len(allowedStockLocs) == 0 {
			return nil, nil
		}
		placeholders := make([]string, 0, len(allowedStockLocs))
		for locID := range allowedStockLocs {
			placeholders = append(placeholders, "?")
			args = append(args, locID)
		}
		query += "\n  AND l.location_id IN (" + strings.Join(placeholders, ",") + ")"
	}
	query += "\nORDER BY l.id ASC"

	rows, err := tx.QueryContext(ctx, query, args...)
	if err != nil {
		return nil, err
	}
	var out []ledgerWasteRow
	for rows.Next() {
		var r ledgerWasteRow
		var qtyStr string
		if err := rows.Scan(&r.stockLocationID, &r.productID, &qtyStr, &r.referenceType, &r.referenceID, &r.createdAt); err != nil {
			_ = rows.Close()
			return nil, err
		}
		qty, ok := parsePositiveDecimalScaled(qtyStr, 3)
		if !ok || qty <= 0 {
			continue
		}
		r.quantityThousandths = qty
		out = append(out, r)
	}
	if err := rows.Err(); err != nil {
		_ = rows.Close()
		return nil, err
	}
	return out, rows.Close()
}

func readProductsCostMetaTx(ctx context.Context, tx *sql.Tx, businessID int64, productIDs []int64) (map[int64]productCostMeta, error) {
	out := make(map[int64]productCostMeta, len(productIDs))
	if len(productIDs) == 0 {
		return out, nil
	}
	placeholders := make([]string, len(productIDs))
	args := make([]any, 0, len(productIDs)+1)
	args = append(args, businessID)
	for i, id := range productIDs {
		placeholders[i] = "?"
		args = append(args, id)
	}
	query := `
SELECT
	id,
	COALESCE(name, '') AS name,
	COALESCE(unit, '') AS unit,
	COALESCE(currency, '') AS currency,
	CAST(cost_price AS CHAR) AS cost_price_str
FROM erp_products
WHERE business_id = ?
  AND id IN (` + strings.Join(placeholders, ",") + `)`

	rows, err := tx.QueryContext(ctx, query, args...)
	if err != nil {
		return nil, err
	}
	for rows.Next() {
		var id int64
		var name, unit, curr, costStr string
		if err := rows.Scan(&id, &name, &unit, &curr, &costStr); err != nil {
			_ = rows.Close()
			return nil, err
		}
		costMicros, _ := parsePositiveDecimalScaled(costStr, 6)
		out[id] = productCostMeta{
			name:           strings.TrimSpace(name),
			unit:           strings.TrimSpace(unit),
			currency:       currency.Normalize(curr),
			costPriceMicro: costMicros,
		}
	}
	if err := rows.Err(); err != nil {
		_ = rows.Close()
		return nil, err
	}
	return out, rows.Close()
}

func readCostLayersTx(ctx context.Context, tx *sql.Tx, businessID int64, productIDs []int64) (map[int64][]costLayerMeta, error) {
	out := make(map[int64][]costLayerMeta)
	if len(productIDs) == 0 {
		return out, nil
	}
	placeholders := make([]string, len(productIDs))
	args := make([]any, 0, len(productIDs)+1)
	args = append(args, businessID)
	for i, id := range productIDs {
		placeholders[i] = "?"
		args = append(args, id)
	}
	query := `
SELECT
	product_id,
	location_id,
	CAST(unit_cost AS CHAR) AS unit_cost_str,
	received_at
FROM inventory_cost_layers
WHERE business_id = ?
  AND product_id IN (` + strings.Join(placeholders, ",") + `)
  AND unit_cost > 0
ORDER BY received_at DESC, id DESC`

	rows, err := tx.QueryContext(ctx, query, args...)
	if err != nil {
		return nil, err
	}
	for rows.Next() {
		var productID, locID int64
		var costStr string
		var receivedAt time.Time
		if err := rows.Scan(&productID, &locID, &costStr, &receivedAt); err != nil {
			_ = rows.Close()
			return nil, err
		}
		unitMicros, ok := parsePositiveDecimalScaled(costStr, 6)
		if !ok || unitMicros <= 0 {
			continue
		}
		out[productID] = append(out[productID], costLayerMeta{
			locationID:     locID,
			unitCostMicros: unitMicros,
			receivedAt:     receivedAt,
		})
	}
	if err := rows.Err(); err != nil {
		_ = rows.Close()
		return nil, err
	}
	return out, rows.Close()
}

// parsePositiveDecimalScaled parses a non-negative decimal string into exact
// scaled integer units (10^scale) with zero floating-point conversion.
func parsePositiveDecimalScaled(raw string, scale int) (int64, bool) {
	s := strings.TrimSpace(raw)
	if s == "" {
		return 0, false
	}
	s = strings.TrimPrefix(s, "+")
	if strings.HasPrefix(s, "-") {
		return 0, false
	}
	parts := strings.SplitN(s, ".", 2)
	wholeStr := parts[0]
	if wholeStr == "" {
		wholeStr = "0"
	}
	whole, err := strconv.ParseInt(wholeStr, 10, 64)
	if err != nil || whole < 0 {
		return 0, false
	}
	mult := int64(1)
	for i := 0; i < scale; i++ {
		mult *= 10
	}
	var frac int64
	if len(parts) == 2 {
		f := parts[1]
		if len(f) > scale {
			f = f[:scale]
		}
		for len(f) < scale {
			f += "0"
		}
		frac, err = strconv.ParseInt(f, 10, 64)
		if err != nil || frac < 0 {
			return 0, false
		}
	}
	return whole*mult + frac, true
}
