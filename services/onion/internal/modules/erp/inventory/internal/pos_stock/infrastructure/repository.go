package infrastructure

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"strings"

	"github.com/voxire/onion/internal/modules/erp/internal/stock"
	"github.com/voxire/onion/internal/modules/erp/inventory/internal/pos_stock/domain"
	"github.com/voxire/onion/internal/modules/erp/inventory/internal/pos_stock/infrastructure/persistence/sqlc"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/sqlutil"
)

type BranchInfo struct {
	Exists      bool
	Name        string
	WarehouseID int64
}

type BranchInfoReader func(ctx context.Context, businessID, branchID int64) (exists bool, name string, warehouseID int64, err error)

type Repository struct {
	branchExists func(context.Context, int64, int64) (bool, error)
	branchInfo   BranchInfoReader
	queries      *sqlc.Queries
	pool         *sql.DB
}

func NewRepository(db *sql.DB) *Repository {
	return &Repository{queries: sqlc.New(db), pool: db}
}

func (r *Repository) ListMovements(ctx context.Context, businessID, branchID, productID int64) ([]domain.StockMovement, error) {
	locationID, err := r.lookupBranchLocationID(ctx, businessID, branchID)
	if err != nil {
		logger.Ctx(ctx).Error("Failed to resolve stock location for movements", logger.Error(err))
		return nil, err
	}
	if locationID == 0 {
		return []domain.StockMovement{}, nil
	}
	rows, err := r.queries.ListPOSStockMovements(ctx, sqlc.ListPOSStockMovementsParams{
		BusinessID: businessID,
		LocationID: locationID,
		ProductID:  productID,
	})
	if err != nil {
		logger.Ctx(ctx).Error("Failed to list stock movements", logger.Error(err))
		return nil, err
	}

	movements := make([]domain.StockMovement, 0, len(rows))
	for _, row := range rows {
		m := domain.StockMovement{
			ID:         row.ID,
			BusinessID: businessID,
			BranchID:   branchID,
			ProductID:  row.ProductID,
			Type:       posMovementType(string(row.EntryType)),
			Quantity:   sqlutil.DecimalToFloat(row.QuantityChange),
		}
		if row.ReferenceID.Valid {
			m.ReferenceID = &row.ReferenceID.Int64
		}
		if row.ReferenceType.Valid {
			m.ReferenceType = &row.ReferenceType.String
		}
		if row.Note.Valid {
			m.Note = &row.Note.String
		}
		if row.EmployeeID.Valid {
			m.EmployeeID = &row.EmployeeID.Int64
		}
		if row.CreatedAt.Valid {
			m.CreatedAt = row.CreatedAt.Time
		}
		movements = append(movements, m)
	}
	return movements, nil
}

func (r *Repository) ReceiveStock(ctx context.Context, input domain.ReceiveStockInput) (int64, error) {
	return r.applySingleMovement(ctx, movementInput{
		BusinessID:  input.BusinessID,
		BranchID:    input.BranchID,
		ProductID:   input.ProductID,
		EntryType:   stock.EntryPurchase,
		DisplayType: "receive",
		Change:      input.Quantity,
		Note:        stringPtrValue(input.Note),
		EmployeeID:  input.EmployeeID,
	})
}

func (r *Repository) AdjustStock(ctx context.Context, input domain.AdjustStockInput) (int64, error) {
	return r.applySingleMovement(ctx, movementInput{
		BusinessID:  input.BusinessID,
		BranchID:    input.BranchID,
		ProductID:   input.ProductID,
		EntryType:   stock.EntryAdjustment,
		DisplayType: "adjust",
		Change:      input.Quantity,
		Note:        stringPtrValue(input.Note),
		EmployeeID:  input.EmployeeID,
	})
}

// RecordWaste takes wasted stock out. A product without a recipe must be
// active and track inventory, as before. A product with a recipe takes out its
// ingredients that track inventory instead of itself, as a sale does: it need
// not track stock of its own, and a deactivated ingredient still comes out.
// Everything moves in one transaction, and the last ingredient row's ledger id
// is returned (0 when none of them track inventory).
func (r *Repository) RecordWaste(ctx context.Context, input domain.WasteStockInput) (id int64, err error) {
	branch, err := r.readBranchInfo(ctx, input.BusinessID, input.BranchID)
	if err != nil {
		return 0, err
	}
	tx, err := r.pool.BeginTx(ctx, nil)
	if err != nil {
		logger.Ctx(ctx).Error("Failed to begin POS waste", logger.Error(err))
		return 0, err
	}
	defer rollbackOnError(tx, &err)

	wasted, err := recipeItems(ctx, tx, domain.RecordedOrderInventory{
		BusinessID: input.BusinessID,
		Items:      []domain.OrderInventoryItem{{ProductID: input.ProductID, Quantity: input.Quantity}},
	})
	if err != nil {
		logger.Ctx(ctx).Error("Failed to expand recipe for POS waste", logger.Any("product_id", input.ProductID), logger.Error(err))
		return 0, err
	}
	waste := func(item domain.OrderInventoryItem) movementInput {
		return movementInput{
			BusinessID:  input.BusinessID,
			BranchID:    input.BranchID,
			ProductID:   item.ProductID,
			EntryType:   stock.EntryWaste,
			DisplayType: "waste",
			Change:      -item.Quantity,
			Note:        stringPtrValue(input.Note),
			EmployeeID:  input.EmployeeID,
		}
	}
	if len(wasted) == 1 && wasted[0].ProductID == input.ProductID {
		id, err = r.applyMovementTx(ctx, tx, waste(wasted[0]), branch)
		if err != nil {
			return 0, err
		}
	} else {
		if err = r.productExists(ctx, tx, input.BusinessID, input.ProductID); err != nil {
			return 0, err
		}
		for _, item := range wasted {
			tracked, trackErr := r.tracksInventory(ctx, tx, input.BusinessID, item.ProductID)
			if trackErr != nil {
				err = trackErr
				return 0, err
			}
			if !tracked {
				continue
			}
			id, err = r.applyBranchMovementTx(ctx, tx, waste(item), branch)
			if err != nil {
				return 0, err
			}
		}
	}
	if err = tx.Commit(); err != nil {
		logger.Ctx(ctx).Error("Failed to commit POS waste", logger.Error(err))
		return 0, err
	}
	return id, nil
}

// productExists confirms a recipe product belongs to the business, whatever
// its own tracking or active state.
func (r *Repository) productExists(ctx context.Context, tx *sql.Tx, businessID, productID int64) error {
	var found int
	err := tx.QueryRowContext(ctx, `
		SELECT 1
		FROM erp_products
		WHERE business_id = ? AND id = ?`, businessID, productID).Scan(&found)
	if errors.Is(err, sql.ErrNoRows) {
		return domain.ErrInventoryNotFound
	}
	if err != nil {
		logger.Ctx(ctx).Error("Failed to read recipe product for POS waste", logger.Any("product_id", productID), logger.Error(err))
		return err
	}
	return nil
}

// tracksInventory reads an ingredient's tracking flag. It takes no lock: the
// stock movement that follows locks the level row and then the product row,
// the order every stock writer uses, and locking the product first here would
// reverse it.
func (r *Repository) tracksInventory(ctx context.Context, tx *sql.Tx, businessID, productID int64) (bool, error) {
	var tracks sql.NullBool
	err := tx.QueryRowContext(ctx, `
		SELECT track_inventory
		FROM erp_products
		WHERE business_id = ? AND id = ?`, businessID, productID).Scan(&tracks)
	if errors.Is(err, sql.ErrNoRows) {
		return false, nil
	}
	if err != nil {
		logger.Ctx(ctx).Error("Failed to read ingredient tracking for POS waste", logger.Any("product_id", productID), logger.Error(err))
		return false, err
	}
	return tracks.Valid && tracks.Bool, nil
}

func (r *Repository) TransferStock(ctx context.Context, input domain.TransferStockInput) (int64, error) {
	fromBranch, err := r.readBranchInfo(ctx, input.BusinessID, input.FromBranchID)
	if err != nil {
		return 0, err
	}
	toBranch, err := r.readBranchInfo(ctx, input.BusinessID, input.ToBranchID)
	if err != nil {
		return 0, err
	}

	tx, err := r.pool.BeginTx(ctx, nil)
	if err != nil {
		logger.Ctx(ctx).Error("Failed to begin POS stock transfer", logger.Error(err))
		return 0, err
	}
	defer rollbackOnError(tx, &err)

	if err = r.ensureInventoryProduct(ctx, tx, input.BusinessID, input.ProductID); err != nil {
		return 0, err
	}
	fromLocationID, err := stock.POSBranchWarehouseLocationID(ctx, tx, input.BusinessID, input.FromBranchID, fromBranch.Name, fromBranch.WarehouseID)
	if err != nil {
		logger.Ctx(ctx).Error("Failed to resolve POS transfer source location", logger.Error(err))
		return 0, err
	}
	toLocationID, err := stock.POSBranchWarehouseLocationID(ctx, tx, input.BusinessID, input.ToBranchID, toBranch.Name, toBranch.WarehouseID)
	if err != nil {
		logger.Ctx(ctx).Error("Failed to resolve POS transfer destination location", logger.Error(err))
		return 0, err
	}

	note := stringPtrValue(input.Note)
	outID, inID, err := stock.TransferTx(ctx, tx, stock.Movement{
		BusinessID:    input.BusinessID,
		LocationID:    fromLocationID,
		ProductID:     input.ProductID,
		EntryType:     stock.EntryTransferOut,
		Change:        -input.Quantity,
		ReferenceType: "pos_stock_movement",
		Channel:       "pos",
		Note:          note,
		EmployeeID:    input.EmployeeID,
		CreatedBy:     input.EmployeeID,
	}, stock.Movement{
		BusinessID:    input.BusinessID,
		LocationID:    toLocationID,
		ProductID:     input.ProductID,
		EntryType:     stock.EntryTransferIn,
		Change:        input.Quantity,
		ReferenceType: "pos_stock_transfer",
		Channel:       "pos",
		Note:          note,
		EmployeeID:    input.EmployeeID,
		CreatedBy:     input.EmployeeID,
	})
	if errors.Is(err, stock.ErrInsufficientStock) {
		err = domain.ErrInsufficientStock
		return 0, err
	}
	if err != nil {
		logger.Ctx(ctx).Error("Failed to apply POS stock transfer", logger.Error(err))
		return 0, err
	}

	// The outbound row's id groups the pair; the inbound row also references it.
	qtx := r.queries.WithTx(tx)
	if err = qtx.UpdateStockLedgerTransferGroup(ctx, sqlc.UpdateStockLedgerTransferGroupParams{
		TransferGroup: sql.NullInt64{Int64: outID, Valid: true},
		ID:            outID,
		BusinessID:    input.BusinessID,
	}); err != nil {
		logger.Ctx(ctx).Error("Failed to mark POS transfer out group", logger.Error(err))
		return 0, err
	}
	if err = qtx.LinkStockLedgerTransferIn(ctx, sqlc.LinkStockLedgerTransferInParams{
		TransferGroup: sql.NullInt64{Int64: outID, Valid: true},
		ReferenceID:   sql.NullInt64{Int64: outID, Valid: true},
		ID:            inID,
		BusinessID:    input.BusinessID,
	}); err != nil {
		logger.Ctx(ctx).Error("Failed to link POS transfer in", logger.Error(err))
		return 0, err
	}

	if err = tx.Commit(); err != nil {
		logger.Ctx(ctx).Error("Failed to commit POS stock transfer", logger.Error(err))
		return 0, err
	}
	return inID, nil
}

func (r *Repository) CreateMovement(ctx context.Context, businessID, branchID, productID int64, movementType string, quantity float64, referenceID *int64, referenceType, note *string, employeeID *int64) (int64, error) {
	entryType := entryTypeForMovement(movementType)
	return r.applySingleMovement(ctx, movementInput{
		BusinessID:    businessID,
		BranchID:      branchID,
		ProductID:     productID,
		EntryType:     entryType,
		DisplayType:   movementType,
		Change:        quantity,
		ReferenceID:   referenceID,
		ReferenceType: stringPtrValue(referenceType),
		Note:          stringPtrValue(note),
		EmployeeID:    employeeID,
	})
}

func (r *Repository) UpdateInventory(ctx context.Context, businessID, branchID, productID int64, quantityDelta float64) error {
	_, err := r.applySingleMovement(ctx, movementInput{
		BusinessID:  businessID,
		BranchID:    branchID,
		ProductID:   productID,
		EntryType:   stock.EntryAdjustment,
		DisplayType: "adjust",
		Change:      quantityDelta,
	})
	return err
}

func (r *Repository) SetInventoryQuantity(ctx context.Context, businessID, branchID, productID int64, quantity float64) error {
	branch, err := r.readBranchInfo(ctx, businessID, branchID)
	if err != nil {
		return err
	}
	tx, err := r.pool.BeginTx(ctx, nil)
	if err != nil {
		logger.Ctx(ctx).Error("Failed to begin POS stock count", logger.Error(err))
		return err
	}
	defer rollbackOnError(tx, &err)

	if err = r.ensureInventoryProduct(ctx, tx, businessID, productID); err != nil {
		return err
	}
	locationID, err := stock.POSBranchWarehouseLocationID(ctx, tx, businessID, branchID, branch.Name, branch.WarehouseID)
	if err != nil {
		logger.Ctx(ctx).Error("Failed to resolve POS branch stock location", logger.Error(err))
		return err
	}
	_, _, err = stock.SetLevelTx(ctx, tx, stock.Movement{
		BusinessID:    businessID,
		LocationID:    locationID,
		ProductID:     productID,
		EntryType:     stock.EntryCount,
		ReferenceType: "pos_stock_count",
		Channel:       "pos",
		AllowNegative: false,
	}, quantity)
	if errors.Is(err, stock.ErrInsufficientStock) {
		return domain.ErrInsufficientStock
	}
	if err != nil {
		logger.Ctx(ctx).Error("Failed to set POS branch inventory quantity", logger.Error(err))
		return err
	}
	if err = tx.Commit(); err != nil {
		logger.Ctx(ctx).Error("Failed to commit POS stock count", logger.Error(err))
		return err
	}
	return nil
}

func (r *Repository) ListBranchInventory(ctx context.Context, businessID, branchID int64) ([]domain.BranchInventory, error) {
	locationID, err := r.lookupBranchLocationID(ctx, businessID, branchID)
	if err != nil {
		logger.Ctx(ctx).Error("Failed to resolve stock location for branch inventory", logger.Error(err))
		return nil, err
	}
	rows, err := r.queries.ListBranchInventory(ctx, sqlc.ListBranchInventoryParams{
		LocationID: locationID,
		BusinessID: businessID,
	})
	if err != nil {
		logger.Ctx(ctx).Error("Failed to list branch inventory", logger.Error(err))
		return nil, err
	}
	return mapBranchInventoryRows(ctx, rows, businessID, branchID)
}

func (r *Repository) ListLowStockItems(ctx context.Context, businessID, branchID int64) ([]domain.BranchInventory, error) {
	locationID, err := r.lookupBranchLocationID(ctx, businessID, branchID)
	if err != nil {
		logger.Ctx(ctx).Error("Failed to resolve stock location for low stock items", logger.Error(err))
		return nil, err
	}
	rows, err := r.queries.ListLowStockBranchInventory(ctx, sqlc.ListLowStockBranchInventoryParams{
		LocationID: locationID,
		BusinessID: businessID,
	})
	if err != nil {
		logger.Ctx(ctx).Error("Failed to list low stock items", logger.Error(err))
		return nil, err
	}
	converted := make([]sqlc.ListBranchInventoryRow, len(rows))
	for i, row := range rows {
		converted[i] = sqlc.ListBranchInventoryRow(row)
	}
	return mapBranchInventoryRows(ctx, converted, businessID, branchID)
}

func (r *Repository) GetInventoryItem(ctx context.Context, businessID, branchID, productID int64) (domain.BranchInventory, error) {
	locationID, err := r.lookupBranchLocationID(ctx, businessID, branchID)
	if err != nil {
		logger.Ctx(ctx).Error("Failed to resolve stock location for inventory item", logger.Error(err))
		return domain.BranchInventory{}, err
	}
	rows, err := r.queries.GetBranchInventoryItem(ctx, sqlc.GetBranchInventoryItemParams{
		LocationID: locationID,
		BusinessID: businessID,
		ID:         productID,
	})
	if err != nil {
		logger.Ctx(ctx).Error("Failed to get inventory item", logger.Error(err))
		return domain.BranchInventory{}, err
	}
	converted := make([]sqlc.ListBranchInventoryRow, len(rows))
	for i, row := range rows {
		converted[i] = sqlc.ListBranchInventoryRow(row)
	}
	items, err := mapBranchInventoryRows(ctx, converted, businessID, branchID)
	if err != nil {
		return domain.BranchInventory{}, err
	}
	if len(items) == 0 {
		return domain.BranchInventory{}, domain.ErrInventoryNotFound
	}
	return items[0], nil
}

type movementInput struct {
	BusinessID     int64
	BranchID       int64
	ProductID      int64
	EntryType      stock.EntryType
	DisplayType    string
	Change         float64
	ReferenceID    *int64
	ReferenceType  string
	Note           string
	EmployeeID     *int64
	TransferGroup  *int64
	AllowNegative  bool
	SkipProductLog bool
}

func (r *Repository) applySingleMovement(ctx context.Context, input movementInput) (id int64, err error) {
	branch, err := r.readBranchInfo(ctx, input.BusinessID, input.BranchID)
	if err != nil {
		return 0, err
	}

	tx, err := r.pool.BeginTx(ctx, nil)
	if err != nil {
		logger.Ctx(ctx).Error("Failed to begin POS stock movement", logger.Error(err))
		return 0, err
	}
	defer rollbackOnError(tx, &err)

	id, err = r.applyMovementTx(ctx, tx, input, branch)
	if err != nil {
		return 0, err
	}
	if err = tx.Commit(); err != nil {
		logger.Ctx(ctx).Error("Failed to commit POS stock movement", logger.Error(err))
		return 0, err
	}
	return id, nil
}

func (r *Repository) applyMovementTx(ctx context.Context, tx *sql.Tx, input movementInput, branch BranchInfo) (int64, error) {
	if err := r.ensureInventoryProduct(ctx, tx, input.BusinessID, input.ProductID); err != nil {
		return 0, err
	}
	return r.applyBranchMovementTx(ctx, tx, input, branch)
}

// applyBranchMovementTx is applyMovementTx for a product the caller has
// already checked.
func (r *Repository) applyBranchMovementTx(ctx context.Context, tx *sql.Tx, input movementInput, branch BranchInfo) (int64, error) {
	locationID, err := stock.POSBranchWarehouseLocationID(ctx, tx, input.BusinessID, input.BranchID, branch.Name, branch.WarehouseID)
	if err != nil {
		logger.Ctx(ctx).Error("Failed to resolve POS branch stock location", logger.Error(err))
		return 0, err
	}

	referenceType := input.ReferenceType
	if referenceType == "" {
		referenceType = "pos_stock_movement"
	}
	_, _, err = stock.ApplyMovementTx(ctx, tx, stock.Movement{
		BusinessID:    input.BusinessID,
		LocationID:    locationID,
		ProductID:     input.ProductID,
		EntryType:     input.EntryType,
		Change:        input.Change,
		ReferenceID:   input.ReferenceID,
		ReferenceType: referenceType,
		Channel:       "pos",
		Note:          input.Note,
		EmployeeID:    input.EmployeeID,
		CreatedBy:     input.EmployeeID,
		TransferGroup: input.TransferGroup,
		AllowNegative: input.AllowNegative,
	})
	if errors.Is(err, stock.ErrInsufficientStock) {
		return 0, domain.ErrInsufficientStock
	}
	if err != nil {
		logger.Ctx(ctx).Error("Failed to apply POS stock movement", logger.Error(err))
		return 0, err
	}

	ledgerID, err := lastStockLedgerID(ctx, r.queries.WithTx(tx), input.BusinessID, locationID, input.ProductID)
	if err != nil {
		logger.Ctx(ctx).Error("Failed to read POS stock ledger id", logger.Error(err))
		return 0, err
	}
	return ledgerID, nil
}

func (r *Repository) ensureInventoryProduct(ctx context.Context, tx *sql.Tx, businessID, productID int64) error {
	_, err := r.queries.WithTx(tx).InventoryProductExists(ctx, sqlc.InventoryProductExistsParams{
		BusinessID: businessID,
		ID:         productID,
	})
	if errors.Is(err, sql.ErrNoRows) {
		return domain.ErrInventoryNotFound
	}
	if err != nil {
		logger.Ctx(ctx).Error("Failed to validate POS stock product", logger.Error(err))
		return err
	}
	return nil
}

func (r *Repository) WithBranchReader(exists func(context.Context, int64, int64) (bool, error)) *Repository {
	r.branchExists = exists
	return r
}

func (r *Repository) WithBranchInfoReader(read BranchInfoReader) *Repository {
	r.branchInfo = read
	if read != nil {
		r.branchExists = func(ctx context.Context, businessID, branchID int64) (bool, error) {
			exists, _, _, err := read(ctx, businessID, branchID)
			return exists, err
		}
	}
	return r
}

func (r *Repository) readBranchInfo(ctx context.Context, businessID, branchID int64) (BranchInfo, error) {
	if branchID == 0 {
		return BranchInfo{Exists: true}, nil
	}
	if r.branchInfo != nil {
		exists, name, warehouseID, err := r.branchInfo(ctx, businessID, branchID)
		if err != nil {
			return BranchInfo{}, err
		}
		if !exists {
			return BranchInfo{}, fmt.Errorf("POS branch %d is outside business %d: %w", branchID, businessID, sql.ErrNoRows)
		}
		return BranchInfo{Exists: true, Name: name, WarehouseID: warehouseID}, nil
	}
	if err := r.validateBranch(ctx, businessID, branchID); err != nil {
		return BranchInfo{}, err
	}
	return BranchInfo{Exists: true}, nil
}

// lookupBranchLocationID resolves the stock_locations.id for a branch on
// read-only endpoints without creating a row or failing on unknown branches.
func (r *Repository) lookupBranchLocationID(ctx context.Context, businessID, branchID int64) (int64, error) {
	var branch BranchInfo
	if branchID > 0 {
		if r.branchInfo != nil {
			exists, name, warehouseID, err := r.branchInfo(ctx, businessID, branchID)
			if err != nil {
				return 0, err
			}
			if !exists {
				return 0, nil
			}
			branch = BranchInfo{Exists: true, Name: name, WarehouseID: warehouseID}
		} else if r.branchExists != nil {
			exists, err := r.branchExists(ctx, businessID, branchID)
			if err != nil {
				return 0, err
			}
			if !exists {
				return 0, nil
			}
			branch = BranchInfo{Exists: true}
		}
	}
	return stock.LookupPOSBranchWarehouseLocationID(ctx, r.pool, businessID, branchID, branch.Name, branch.WarehouseID)
}

func (r *Repository) validateBranch(ctx context.Context, businessID, branchID int64) error {
	if branchID == 0 {
		return nil
	}
	if r.branchExists == nil {
		return fmt.Errorf("inventory requires a POS branch reader")
	}
	exists, err := r.branchExists(ctx, businessID, branchID)
	if err != nil {
		return err
	}
	if !exists {
		return fmt.Errorf("POS branch %d is outside business %d: %w", branchID, businessID, sql.ErrNoRows)
	}
	return nil
}

func mapBranchInventoryRows(_ context.Context, rows []sqlc.ListBranchInventoryRow, businessID, branchID int64) ([]domain.BranchInventory, error) {
	items := make([]domain.BranchInventory, 0, len(rows))
	for _, row := range rows {
		item := domain.BranchInventory{
			ID:         row.ID,
			ProductID:  row.ProductID,
			BusinessID: businessID,
			BranchID:   branchID,
			Name:       row.Name,
			Quantity:   sqlutil.DecimalToFloat(row.Quantity),
		}
		if row.Sku.Valid {
			item.SKU = row.Sku.String
		}
		if row.Unit.Valid && strings.TrimSpace(row.Unit.String) != "" {
			item.Unit = row.Unit.String
		} else {
			item.Unit = "units"
		}
		if row.ReorderPoint.Valid {
			rp := sqlutil.DecimalToFloat(row.ReorderPoint.String)
			item.ReorderPoint = &rp
		}
		if row.ReorderQuantity.Valid {
			rq := sqlutil.DecimalToFloat(row.ReorderQuantity.String)
			item.ReorderQuantity = &rq
		}
		if row.LowStockThreshold.Valid {
			threshold := sqlutil.DecimalToFloat(row.LowStockThreshold.String)
			item.LowStockThreshold = &threshold
		}
		if row.UpdatedAt.Valid {
			item.UpdatedAt = row.UpdatedAt.Time
		}
		items = append(items, item)
	}
	return items, nil
}

func lastStockLedgerID(ctx context.Context, qtx *sqlc.Queries, businessID, locationID, productID int64) (int64, error) {
	return qtx.LastStockLedgerID(ctx, sqlc.LastStockLedgerIDParams{
		BusinessID: businessID,
		LocationID: locationID,
		ProductID:  productID,
	})
}

func rollbackOnError(tx *sql.Tx, err *error) {
	if err != nil && *err != nil {
		_ = tx.Rollback()
	}
}

func posMovementType(entryType string) string {
	switch entryType {
	case string(stock.EntryPurchase):
		return "receive"
	case string(stock.EntryAdjustment):
		return "adjust"
	default:
		return entryType
	}
}

func entryTypeForMovement(movementType string) stock.EntryType {
	switch movementType {
	case "receive":
		return stock.EntryPurchase
	case "adjust":
		return stock.EntryAdjustment
	case "waste":
		return stock.EntryWaste
	case "transfer_in":
		return stock.EntryTransferIn
	case "transfer_out":
		return stock.EntryTransferOut
	case "sale":
		return stock.EntrySale
	case "return":
		return stock.EntryReturn
	default:
		return stock.EntryAdjustment
	}
}

func stringPtrValue(s *string) string {
	if s == nil {
		return ""
	}
	return strings.TrimSpace(*s)
}
