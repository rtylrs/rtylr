package api

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"net/http"
	"strconv"
	"strings"

	"github.com/voxire/onion/internal/modules/erp/inventory/internal/application"
	"github.com/voxire/onion/internal/modules/erp/inventory/internal/domain"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/platform/tenant"
	erpinventoryv1 "github.com/voxire/voxie/gen/go/erp/inventory/v1"
)

type InventoryAPI struct {
	Service *application.Service
}

func NewInventoryAPI(service *application.Service) *InventoryAPI {
	return &InventoryAPI{Service: service}
}

func (a *InventoryAPI) GetInventoryReport(ctx context.Context, req *erpinventoryv1.GetInventoryReportRequest) (*erpinventoryv1.GetInventoryReportResponse, error) {
	ownerID, err := inventoryOwnerID(ctx, "erp:inventory:view")
	if err != nil {
		return nil, err
	}
	page, listErr := a.Service.GetInventoryReportPage(ctx, ownerID, req.GetLimit(), req.GetOffset())
	if listErr != nil {
		return nil, inventoryStatusError(http.StatusInternalServerError, "Failed to get inventory report")
	}
	out := make([]*erpinventoryv1.InventoryReportItem, 0, len(page.Items))
	for _, item := range page.Items {
		out = append(out, newInventoryReportItemPayload(item))
	}
	return &erpinventoryv1.GetInventoryReportResponse{
		Items:      out,
		TotalValue: page.TotalValue,
		HasMore:    page.HasMore,
		Limit:      page.Limit,
		Offset:     page.Offset,
		Total:      page.Total,
	}, nil
}

func (a *InventoryAPI) GetLowStock(ctx context.Context, req *erpinventoryv1.GetLowStockRequest) (*erpinventoryv1.GetLowStockResponse, error) {
	ownerID, err := inventoryOwnerID(ctx, "erp:inventory:view")
	if err != nil {
		return nil, err
	}
	page, listErr := a.Service.GetLowStockProductsPage(ctx, ownerID, req.GetLimit(), req.GetOffset())
	if listErr != nil {
		return nil, inventoryStatusError(http.StatusInternalServerError, "Failed to get low stock products")
	}
	out := make([]*erpinventoryv1.InventoryReportItem, 0, len(page.Items))
	for _, item := range page.Items {
		out = append(out, newInventoryReportItemPayload(item))
	}
	return &erpinventoryv1.GetLowStockResponse{
		Items:   out,
		Count:   page.Total,
		HasMore: page.HasMore,
		Limit:   page.Limit,
		Offset:  page.Offset,
		Total:   page.Total,
	}, nil
}

func (a *InventoryAPI) GetValuation(ctx context.Context, req *erpinventoryv1.GetValuationRequest) (*erpinventoryv1.GetValuationResponse, error) {
	ownerID, err := inventoryOwnerID(ctx, "erp:inventory:view")
	if err != nil {
		return nil, err
	}
	page, listErr := a.Service.GetValuationPage(ctx, ownerID, req.GetLimit(), req.GetOffset())
	if listErr != nil {
		return nil, inventoryStatusError(http.StatusInternalServerError, "Failed to get inventory valuation")
	}
	out := make([]*erpinventoryv1.ValuationItem, 0, len(page.Items))
	for _, item := range page.Items {
		out = append(out, newValuationItemPayload(item))
	}
	return &erpinventoryv1.GetValuationResponse{
		Items:      out,
		TotalValue: page.TotalValue,
		HasMore:    page.HasMore,
		Limit:      page.Limit,
		Offset:     page.Offset,
		Total:      page.Total,
	}, nil
}

func (a *InventoryAPI) AdjustInventory(ctx context.Context, req *erpinventoryv1.AdjustInventoryRequest) (*erpinventoryv1.AdjustInventoryResponse, error) {
	ownerID, err := inventoryOwnerID(ctx, "erp:inventory:adjust")
	if err != nil {
		return nil, err
	}
	validTypes := map[string]struct{}{
		string(domain.InventoryTypePurchase):   {},
		string(domain.InventoryTypeSale):       {},
		string(domain.InventoryTypeAdjustment): {},
		string(domain.InventoryTypeReturn):     {},
		string(domain.InventoryTypeWaste):      {},
	}
	if _, ok := validTypes[req.GetType()]; !ok {
		return nil, inventoryStatusError(http.StatusBadRequest, "Invalid type. Must be one of: purchase, sale, adjustment, return, waste")
	}
	txType := domain.InventoryTransactionType(req.GetType())
	change := req.GetChange()
	if change == 0 {
		return nil, inventoryStatusError(http.StatusBadRequest, "Change quantity cannot be zero")
	}
	// Only a correction may carry its own sign; every other type states a
	// quantity and the type decides the direction.
	if change < 0 && txType != domain.InventoryTypeAdjustment {
		return nil, inventoryStatusError(http.StatusBadRequest, "Change must be greater than 0 for this type")
	}
	if txType == domain.InventoryTypeSale || txType == domain.InventoryTypeWaste {
		change = -change
	}
	warehouseID := req.GetWarehouseId()
	if warehouseID < 0 {
		return nil, inventoryStatusError(http.StatusBadRequest, "warehouse_id must be positive")
	}

	adjustErr := a.Service.AdjustInventory(ctx, ownerID, domain.InventoryAdjustInput{
		ProductID:   req.GetProductId(),
		WarehouseID: warehouseID,
		Change:      change,
		Type:        txType,
		Notes:       req.GetNotes(),
	})
	switch {
	case adjustErr == nil:
		return &erpinventoryv1.AdjustInventoryResponse{Message: "Inventory adjusted successfully"}, nil
	case errors.Is(adjustErr, sql.ErrNoRows):
		return nil, inventoryStatusError(http.StatusNotFound, "Product not found")
	case errors.Is(adjustErr, domain.ErrWarehouseNotFound):
		return nil, inventoryStatusError(http.StatusNotFound, "Warehouse not found")
	case errors.Is(adjustErr, domain.ErrWarehouseRequired):
		return nil, inventoryStatusError(http.StatusBadRequest, "Choose the warehouse this change applies to")
	case errors.Is(adjustErr, domain.ErrInsufficientStock):
		return nil, inventoryStatusError(http.StatusConflict, "Not enough stock in this warehouse for this change")
	default:
		return nil, inventoryStatusError(http.StatusInternalServerError, "Failed to adjust inventory")
	}
}

const maxStockLevelProducts = 100

func (a *InventoryAPI) ListStockLevels(ctx context.Context, req *erpinventoryv1.ListStockLevelsRequest) (*erpinventoryv1.ListStockLevelsResponse, error) {
	businessID, err := inventoryOwnerID(ctx, "erp:inventory:view")
	if err != nil {
		return nil, err
	}
	productIDs, parseErr := parseProductIDs(req.GetProductIds())
	if parseErr != nil {
		return nil, inventoryStatusError(http.StatusBadRequest, parseErr.Error())
	}
	levels, err := a.Service.ListStockLevels(ctx, businessID, productIDs)
	if err != nil {
		return nil, inventoryStatusError(http.StatusInternalServerError, "Failed to load stock levels")
	}
	items := make([]*erpinventoryv1.StockLevel, 0, len(levels))
	for _, level := range levels {
		items = append(items, &erpinventoryv1.StockLevel{
			ProductId:    level.ProductID,
			LocationKind: level.LocationKind,
			WarehouseId:  level.WarehouseID,
			LocationName: level.LocationName,
			OnHand:       level.OnHand,
		})
	}
	return &erpinventoryv1.ListStockLevelsResponse{Items: items}, nil
}

func parseProductIDs(raw string) ([]int64, error) {
	seen := map[int64]struct{}{}
	ids := []int64{}
	for _, part := range strings.Split(raw, ",") {
		part = strings.TrimSpace(part)
		if part == "" {
			continue
		}
		id, err := strconv.ParseInt(part, 10, 64)
		if err != nil || id <= 0 {
			return nil, fmt.Errorf("product_ids must be positive integers")
		}
		if _, dup := seen[id]; dup {
			continue
		}
		seen[id] = struct{}{}
		ids = append(ids, id)
	}
	if len(ids) > maxStockLevelProducts {
		return nil, fmt.Errorf("product_ids accepts at most %d ids", maxStockLevelProducts)
	}
	return ids, nil
}

func inventoryOwnerID(ctx context.Context, permission string) (int64, error) {
	authUser, ok := authPkg.GetAuthUser(ctx)
	if !ok || authUser == nil || !authPkg.HasAppPermission(authUser, authorization.AppERP, permission) {
		return 0, onekiterrors.PermissionDenied()
	}
	ownerID, bizErr := tenant.ResolveBusinessID(ctx, authUser.BusinessID, authUser.UserID)
	if bizErr != nil {
		return 0, onekiterrors.PermissionDenied()
	}
	return ownerID, nil
}

func inventoryStatusError(status int, message string) error {
	return onekiterrors.New(status, message)
}
