package infrastructure

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"sort"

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

	quantities := make(map[int64]float64, len(input.Items))
	for _, item := range input.Items {
		quantities[item.ProductID] += item.Quantity
	}
	items := make([]domain.OrderInventoryItem, 0, len(quantities))
	for productID, quantity := range quantities {
		items = append(items, domain.OrderInventoryItem{ProductID: productID, Quantity: quantity})
	}
	sort.Slice(items, func(i, j int) bool { return items[i].ProductID < items[j].ProductID })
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
		tracksInventory := !trackInv.Valid || trackInv.Bool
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
