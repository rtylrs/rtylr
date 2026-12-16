package api

import (
	"context"
	"errors"
	serverHttp "github.com/voxire/onion/internal/platform/server/http"
	"math"
	"net/http"

	"github.com/voxire/onion/internal/modules/pos/orders/internal/application"
	"github.com/voxire/onion/internal/modules/pos/orders/internal/domain"
	"github.com/voxire/onion/internal/platform/onekiterrors"
)

type TransferTableHandler struct{ Service *application.Service }

type TransferTableRequest struct {
	OrderID    int64 `json:"order_id"`
	NewTableID int64 `json:"new_table_id"`
}

type TransferTableResponse struct {
	Success bool `json:"success"`
}

// ---- Compatibility order create/resume -------------------------------------

// The generated order contract predates combo-aware line inputs and item
// replacement. Keep this narrow compatibility boundary in the POS module until
// the public contract can carry those fields; it still uses the same scoped
// application service and pricing resolver as the generated create path.
type OrderCompatItemInput struct {
	MenuItemID     int64   `json:"menu_item_id"`
	ComboID        int64   `json:"combo_id"`
	ModifierIDs    []int64 `json:"modifier_ids"`
	Name           string  `json:"name"`
	SKU            string  `json:"sku"`
	Quantity       float64 `json:"quantity"`
	UnitPrice      float64 `json:"unit_price"`
	DiscountPct    float64 `json:"discount_pct"`
	DiscountAmount float64 `json:"discount_amount"`
	TaxRate        float64 `json:"tax_rate"`
	Notes          string  `json:"notes"`
}

type CreateOrderCompatRequest struct {
	SessionID     int64                  `json:"session_id"`
	TableID       int64                  `json:"table_id"`
	LocationID    int64                  `json:"location_id"`
	Type          string                 `json:"type"`
	CustomerID    int64                  `json:"customer_id"`
	CustomerName  string                 `json:"customer_name"`
	PaymentMethod string                 `json:"payment_method"`
	Notes         string                 `json:"notes"`
	KitchenNotes  string                 `json:"kitchen_notes"`
	Items         []OrderCompatItemInput `json:"items"`
}

type CreateOrderCompatResponse struct {
	OrderID     int64  `json:"order_id"`
	OrderNumber string `json:"order_number"`
	Message     string `json:"message"`
}

type ResumeOrderRequest struct {
	OrderID      int64                  `json:"order_id"`
	TableID      int64                  `json:"table_id"`
	LocationID   int64                  `json:"location_id"`
	Type         string                 `json:"type"`
	CustomerID   int64                  `json:"customer_id"`
	CustomerName string                 `json:"customer_name"`
	Notes        string                 `json:"notes"`
	KitchenNotes string                 `json:"kitchen_notes"`
	Items        []OrderCompatItemInput `json:"items"`
}

type ResumeOrderResponse struct {
	Success bool  `json:"success"`
	OrderID int64 `json:"order_id"`
}

func validateOrderCompatItem(item OrderCompatItemInput) error {
	if item.Quantity <= 0 || math.IsNaN(item.Quantity) || math.IsInf(item.Quantity, 0) {
		return onekiterrors.New(http.StatusBadRequest, "Item quantity must be positive")
	}
	if item.MenuItemID <= 0 && item.ComboID <= 0 {
		return onekiterrors.New(http.StatusBadRequest, "Each item must reference a menu item or combo")
	}
	if item.MenuItemID > 0 && item.ComboID > 0 {
		return onekiterrors.New(http.StatusBadRequest, "Each item cannot reference both a menu item and combo")
	}
	if item.UnitPrice < 0 || item.DiscountPct < 0 || item.DiscountPct > 100 || item.DiscountAmount < 0 || item.TaxRate < 0 {
		return onekiterrors.New(http.StatusBadRequest, "Invalid order item amounts")
	}
	for _, modifierID := range item.ModifierIDs {
		if modifierID <= 0 {
			return onekiterrors.New(http.StatusBadRequest, "Modifier ids must be positive")
		}
	}
	return nil
}

func validateOrderCompatItems(items []OrderCompatItemInput) error {
	if len(items) == 0 {
		return onekiterrors.New(http.StatusBadRequest, "Order must have at least one item")
	}
	for _, item := range items {
		if err := validateOrderCompatItem(item); err != nil {
			return err
		}
	}
	return nil
}

func compatItems(items []OrderCompatItemInput) []domain.OrderItemInput {
	result := make([]domain.OrderItemInput, 0, len(items))
	for _, item := range items {
		result = append(result, domain.OrderItemInput{
			MenuItemID:     item.MenuItemID,
			ComboID:        item.ComboID,
			ModifierIDs:    append([]int64(nil), item.ModifierIDs...),
			Name:           item.Name,
			SKU:            item.SKU,
			Quantity:       item.Quantity,
			UnitPrice:      item.UnitPrice,
			DiscountPct:    item.DiscountPct,
			DiscountAmount: item.DiscountAmount,
			TaxRate:        item.TaxRate,
			Notes:          item.Notes,
		})
	}
	return result
}

type CreateOrderCompatHandler struct{ Service *application.Service }

func (h *CreateOrderCompatHandler) Validate(_ context.Context, req *CreateOrderCompatRequest) error {
	if req.SessionID <= 0 {
		return onekiterrors.New(http.StatusBadRequest, "An open register session is required")
	}
	if req.Type != "" && !domain.IsOrderType(domain.OrderType(req.Type)) {
		return onekiterrors.New(http.StatusBadRequest, "Unsupported order type")
	}
	return validateOrderCompatItems(req.Items)
}

func (h *CreateOrderCompatHandler) Serve(ctx context.Context, req *CreateOrderCompatRequest) (CreateOrderCompatResponse, error) {
	user, authErr := requirePOSPermission(ctx, "pos:orders:create")
	if authErr != nil {
		return CreateOrderCompatResponse{}, authErr
	}
	businessID, bizErr := resolveBusinessID(ctx, user)
	if bizErr != nil {
		return CreateOrderCompatResponse{}, bizErr
	}
	session, sessionErr := h.Service.GetCurrentOpenSession(ctx, businessID, user.UserID)
	if sessionErr != nil {
		return CreateOrderCompatResponse{}, onekiterrors.New(http.StatusBadRequest, "Could not verify the register session")
	}
	if session == nil || session.ID != req.SessionID {
		return CreateOrderCompatResponse{}, onekiterrors.New(http.StatusBadRequest, "The register session is not open for this cashier")
	}

	orderID, err := h.Service.CreateOrder(ctx, businessID, businessID, user.UserID, domain.OrderInput{
		SessionID:     req.SessionID,
		TableID:       req.TableID,
		LocationID:    req.LocationID,
		Type:          domain.OrderType(req.Type),
		CustomerID:    req.CustomerID,
		CustomerName:  req.CustomerName,
		PaymentMethod: domain.PaymentMethod(req.PaymentMethod),
		Notes:         req.Notes,
		KitchenNotes:  req.KitchenNotes,
		Items:         compatItems(req.Items),
	})
	if err != nil {
		return CreateOrderCompatResponse{}, mapOrderCompatError(err)
	}
	order, getErr := h.Service.GetOrder(ctx, businessID, orderID)
	if getErr != nil {
		return CreateOrderCompatResponse{OrderID: orderID, Message: "Order created"}, nil
	}
	return CreateOrderCompatResponse{OrderID: orderID, OrderNumber: order.OrderNumber, Message: "Order created"}, nil
}

type ResumeOrderHandler struct{ Service *application.Service }

func (h *ResumeOrderHandler) Validate(ctx context.Context, req *ResumeOrderRequest) error {
	if req.OrderID <= 0 && serverHttp.PathParam(ctx, "id") == "" {
		return onekiterrors.New(http.StatusBadRequest, "Order id is required")
	}
	if req.Type != "" && !domain.IsOrderType(domain.OrderType(req.Type)) {
		return onekiterrors.New(http.StatusBadRequest, "Unsupported order type")
	}
	return validateOrderCompatItems(req.Items)
}

func (h *ResumeOrderHandler) Serve(ctx context.Context, req *ResumeOrderRequest) (ResumeOrderResponse, error) {
	user, authErr := requirePOSPermission(ctx, "pos:orders:create")
	if authErr != nil {
		return ResumeOrderResponse{}, authErr
	}
	businessID, bizErr := resolveBusinessID(ctx, user)
	if bizErr != nil {
		return ResumeOrderResponse{}, bizErr
	}
	orderID, orderErr := resolveOrderID(ctx, req.OrderID)
	if orderErr != nil {
		return ResumeOrderResponse{}, orderErr
	}

	if err := h.Service.ResumeOrder(ctx, businessID, user.UserID, orderID, domain.OrderInput{
		TableID:      req.TableID,
		LocationID:   req.LocationID,
		Type:         domain.OrderType(req.Type),
		CustomerID:   req.CustomerID,
		CustomerName: req.CustomerName,
		Notes:        req.Notes,
		KitchenNotes: req.KitchenNotes,
		Items:        compatItems(req.Items),
	}); err != nil {
		return ResumeOrderResponse{}, mapOrderCompatError(err)
	}
	return ResumeOrderResponse{Success: true, OrderID: orderID}, nil
}

func mapOrderCompatError(err error) error {
	if refused := orderRefusal(err); refused != nil {
		return refused
	}
	switch {
	case errors.Is(err, domain.ErrSessionNotFound):
		return onekiterrors.New(http.StatusNotFound, "Session not found")
	case errors.Is(err, domain.ErrLocationNotFound):
		return onekiterrors.New(http.StatusNotFound, "Location not found")
	case errors.Is(err, domain.ErrCustomerNotFound):
		return onekiterrors.New(http.StatusNotFound, "Customer not found")
	case errors.Is(err, domain.ErrTableNotFound):
		return onekiterrors.New(http.StatusNotFound, "Table not found")
	case errors.Is(err, domain.ErrOrderNotFound):
		return onekiterrors.New(http.StatusNotFound, "Order not found")
	case errors.Is(err, domain.ErrOrderNotEditable):
		return onekiterrors.New(http.StatusConflict, "Order cannot be edited in its current status")
	case errors.Is(err, domain.ErrPricedItemNotFound):
		return pricedItemResolutionError(err)
	case errors.Is(err, domain.ErrDiscountNotAllowed):
		return onekiterrors.New(http.StatusForbidden, "You cannot apply discounts")
	case errors.Is(err, domain.ErrDiscountExceedsLimit):
		return onekiterrors.New(http.StatusBadRequest, "Discount exceeds your allowed limit")
	default:
		return onekiterrors.New(http.StatusInternalServerError, "Failed to update order")
	}
}

// ---- List Held Orders ----

type ListHeldOrdersHandler struct{ Service *application.Service }

type ListHeldOrdersRequest struct{}

type ListHeldOrdersResponse struct {
	Orders []OrderPayload `json:"orders"`
}
