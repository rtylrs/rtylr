package infrastructure

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"math"
	"strconv"

	"github.com/voxire/onion/internal/modules/erp/internal/recipe"
	"github.com/voxire/onion/internal/modules/erp/internal/stock"
	"github.com/voxire/onion/internal/modules/erp/inventory/internal/pos_stock/domain"
	"github.com/voxire/onion/internal/platform/logger"
)

func (r *Repository) ApplyRecordedOrderInventory(ctx context.Context, input domain.RecordedOrderInventory) (err error) {
	var branch BranchInfo
	if input.LocationKind == "pos_branch" {
		branch, err = r.readBranchInfo(ctx, input.BusinessID, input.LocationID)
	} else {
		err = r.validateBranch(ctx, input.BusinessID, input.LocationID)
	}
	if err != nil {
		logger.Ctx(ctx).Error("Failed to validate branch for order inventory fact",
			logger.Any("business_id", input.BusinessID),
			logger.Any("source_type", input.SourceType),
			logger.Any("source_id", input.SourceID),
			logger.Any("branch_id", input.LocationID),
			logger.Any("return", input.Return),
			logger.Error(err))
		return err
	}
	tx, err := r.pool.BeginTx(ctx, nil)
	if err != nil {
		return err
	}
	defer rollbackOnError(tx, &err)

	if input.Return && input.SourceType == "pos_order" {
		reversed, revErr := r.reverseRecordedPOSSaleTx(ctx, tx, input)
		if revErr != nil {
			err = revErr
			return err
		}
		if reversed {
			if err = tx.Commit(); err != nil {
				return fmt.Errorf("commit recorded order inventory: %w", err)
			}
			return nil
		}
	}

	if !input.Return {
		recorded, recErr := saleRecordedTx(ctx, tx, input)
		if recErr != nil {
			err = recErr
			return err
		}
		if recorded {
			if err = tx.Commit(); err != nil {
				return fmt.Errorf("commit recorded order inventory: %w", err)
			}
			return nil
		}
	}

	var locationID int64
	switch input.LocationKind {
	case "pos_branch":
		locationID, err = stock.POSBranchWarehouseLocationID(ctx, tx, input.BusinessID, input.LocationID, branch.Name, branch.WarehouseID)
	case "default":
		locationID, err = stock.SettingsDefaultLocationID(ctx, tx, input.BusinessID)
	default:
		return fmt.Errorf("unsupported inventory location kind %q", input.LocationKind)
	}
	if err != nil {
		logger.Ctx(ctx).Error("Failed to resolve inventory location for order fact",
			logger.Any("business_id", input.BusinessID),
			logger.Any("source_type", input.SourceType),
			logger.Any("source_id", input.SourceID),
			logger.Any("location_kind", input.LocationKind),
			logger.Any("branch_id", input.LocationID),
			logger.Any("warehouse_id", branch.WarehouseID),
			logger.Error(err))
		return fmt.Errorf("resolve inventory location: %w", err)
	}

	items, err := recipeItems(ctx, tx, input)
	if err != nil {
		logger.Ctx(ctx).Error("Failed to expand recipes for order fact",
			logger.Any("business_id", input.BusinessID),
			logger.Any("source_type", input.SourceType),
			logger.Any("source_id", input.SourceID),
			logger.Error(err))
		return err
	}
	for _, item := range items {
		var trackInv sql.NullBool
		if err = tx.QueryRowContext(ctx, `
			SELECT track_inventory
			FROM erp_products
			WHERE business_id = ? AND id = ?
			FOR UPDATE`, input.BusinessID, item.ProductID).Scan(&trackInv); err != nil {
			if errors.Is(err, sql.ErrNoRows) {
				if input.SourceType == "pos_order" {
					continue
				}
				return fmt.Errorf("inventory product %d is unavailable for business %d: %w", item.ProductID, input.BusinessID, err)
			}
			logger.Ctx(ctx).Error("Failed to read inventory tracking flag for order fact",
				logger.Any("business_id", input.BusinessID),
				logger.Any("source_type", input.SourceType),
				logger.Any("source_id", input.SourceID),
				logger.Any("product_id", item.ProductID),
				logger.Error(err))
			return fmt.Errorf("read inventory tracking for product %d: %w", item.ProductID, err)
		}
		tracksInventory := trackInv.Valid && trackInv.Bool
		if !tracksInventory {
			continue
		}

		entryType := stock.EntrySale
		change := -item.Quantity
		note := "order confirmation"
		if input.Return {
			entryType = stock.EntryReturn
			change = item.Quantity
			note = "order cancellation or refund"
		}
		referenceID := input.SourceID
		_, _, err = stock.ApplyMovementTx(ctx, tx, stock.Movement{
			BusinessID:    input.BusinessID,
			LocationID:    locationID,
			ProductID:     item.ProductID,
			EntryType:     entryType,
			Change:        change,
			ReferenceID:   &referenceID,
			ReferenceType: input.SourceType,
			Channel:       input.Channel,
			Note:          note,
			AllowNegative: input.Channel == "pos",
		})
		if err != nil {
			logger.Ctx(ctx).Error("Failed to apply inventory movement from order fact",
				logger.Any("business_id", input.BusinessID),
				logger.Any("source_type", input.SourceType),
				logger.Any("source_id", input.SourceID),
				logger.Any("product_id", item.ProductID),
				logger.Error(err))
			if errors.Is(err, stock.ErrInsufficientStock) {
				return domain.ErrInsufficientStock
			}
			return fmt.Errorf("apply inventory movement for product %d: %w", item.ProductID, err)
		}
	}

	if err = tx.Commit(); err != nil {
		return fmt.Errorf("commit recorded order inventory: %w", err)
	}
	return nil
}

// saleRecordedTx reports whether this order's sale is already in the ledger.
// Every sale row of one fact is written in one transaction, so any row means
// the whole fact was applied. A redelivery then takes nothing more out, even
// if a recipe changed since and would now expand to other ingredients.
func saleRecordedTx(ctx context.Context, tx *sql.Tx, input domain.RecordedOrderInventory) (bool, error) {
	var found int
	err := tx.QueryRowContext(ctx, `
		SELECT 1
		FROM stock_ledger
		WHERE owner_id = ? AND business_id = ?
		  AND reference_type = ? AND reference_id = ?
		  AND entry_type = 'sale'
		LIMIT 1`, input.BusinessID, input.BusinessID, input.SourceType, input.SourceID).Scan(&found)
	if errors.Is(err, sql.ErrNoRows) {
		return false, nil
	}
	if err != nil {
		return false, fmt.Errorf("check recorded sale: %w", err)
	}
	return true, nil
}

// recipeItems adds up the order's quantities per product and replaces each
// product that has a recipe with its ingredients, in exact thousandths. The
// recipe is read inside the order's transaction, so the version in force when
// the fact is applied is the one used; a refund later reverses the recorded
// sale rows, not a fresh expansion.
func recipeItems(ctx context.Context, tx *sql.Tx, input domain.RecordedOrderInventory) ([]domain.OrderInventoryItem, error) {
	ordered := make([]recipe.Item, 0, len(input.Items))
	for _, item := range input.Items {
		if math.IsNaN(item.Quantity) || math.Abs(item.Quantity) > recipe.MaxQuantity.Float64() {
			return nil, fmt.Errorf("order quantity %v for product %d: %w", item.Quantity, item.ProductID, recipe.ErrQuantityTooLarge)
		}
		// The stock columns keep three decimals, so a weighed line is rounded
		// here exactly as the column would round it.
		ordered = append(ordered, recipe.Item{ProductID: item.ProductID, Quantity: recipe.QuantityOfFloat64(item.Quantity)})
	}
	expanded, err := recipe.Expand(ctx, tx, input.BusinessID, ordered)
	if err != nil {
		return nil, fmt.Errorf("expand recipes: %w", err)
	}
	items := make([]domain.OrderInventoryItem, 0, len(expanded))
	for _, item := range expanded {
		items = append(items, domain.OrderInventoryItem{ProductID: item.ProductID, Quantity: item.Quantity.Float64()})
	}
	return items, nil
}

// reverseRecordedPOSSaleTx credits the exact stock_locations and quantities
// that were originally debited by the POS sale, so refunds stay consistent even
// if a branch's warehouse mapping changed or an item was cancelled after payment.
func (r *Repository) reverseRecordedPOSSaleTx(ctx context.Context, tx *sql.Tx, input domain.RecordedOrderInventory) (bool, error) {
	rows, err := tx.QueryContext(ctx, `
		SELECT location_id, product_id, quantity_change
		FROM stock_ledger
		WHERE owner_id = ? AND business_id = ?
		  AND reference_type = 'pos_order' AND reference_id = ?
		  AND entry_type = 'sale'
		ORDER BY product_id ASC, location_id ASC`,
		input.BusinessID, input.BusinessID, input.SourceID)
	if err != nil {
		logger.Ctx(ctx).Error("Failed to read original POS sale ledger rows for refund",
			logger.Any("business_id", input.BusinessID),
			logger.Any("source_id", input.SourceID),
			logger.Error(err))
		return false, fmt.Errorf("read original sale ledger for refund: %w", err)
	}
	type saleRow struct {
		locationID int64
		productID  int64
		quantity   float64
	}
	var sales []saleRow
	for rows.Next() {
		var locID, prodID int64
		var qtyStr string
		if err := rows.Scan(&locID, &prodID, &qtyStr); err != nil {
			_ = rows.Close()
			return false, fmt.Errorf("scan original sale ledger row: %w", err)
		}
		delta, parseErr := strconv.ParseFloat(qtyStr, 64)
		if parseErr != nil {
			_ = rows.Close()
			return false, fmt.Errorf("parse original sale quantity %q: %w", qtyStr, parseErr)
		}
		qty := math.Abs(delta)
		if qty <= 0 {
			continue
		}
		sales = append(sales, saleRow{locationID: locID, productID: prodID, quantity: qty})
	}
	if err := rows.Err(); err != nil {
		_ = rows.Close()
		return false, fmt.Errorf("iterate original sale ledger rows: %w", err)
	}
	_ = rows.Close()
	if len(sales) == 0 {
		return false, nil
	}

	referenceID := input.SourceID
	for _, s := range sales {
		_, _, err := stock.ApplyMovementTx(ctx, tx, stock.Movement{
			BusinessID:    input.BusinessID,
			LocationID:    s.locationID,
			ProductID:     s.productID,
			EntryType:     stock.EntryReturn,
			Change:        s.quantity,
			ReferenceID:   &referenceID,
			ReferenceType: input.SourceType,
			Channel:       input.Channel,
			Note:          "order cancellation or refund",
			AllowNegative: input.Channel == "pos",
		})
		if err != nil {
			logger.Ctx(ctx).Error("Failed to reverse POS sale inventory movement",
				logger.Any("business_id", input.BusinessID),
				logger.Any("source_id", input.SourceID),
				logger.Any("location_id", s.locationID),
				logger.Any("product_id", s.productID),
				logger.Error(err))
			return false, fmt.Errorf("reverse inventory movement for product %d: %w", s.productID, err)
		}
	}
	return true, nil
}
