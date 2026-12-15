package application

import (
	"context"
	"crypto/subtle"
	"errors"
	"fmt"
	"math"
	"strconv"

	"github.com/google/uuid"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/pos/orders/internal/domain"
	"github.com/voxire/onion/internal/platform/cache/cacher"
	cacheKeys "github.com/voxire/onion/internal/platform/cache/keys"
	"github.com/voxire/onion/internal/platform/paddle"
	"github.com/voxire/onion/internal/platform/poshistory"
	"github.com/voxire/onion/internal/platform/wsbus"
)

func (s *Service) SplitOrder(ctx context.Context, ownerID, orderID int64, splits [][]int64) ([]int64, error) {
	change, err := s.beginOrderChange(ctx, ownerID, orderID)
	if err != nil {
		return nil, err
	}
	ids, err := s.repo.SplitOrder(ctx, ownerID, orderID, splits)
	if err != nil {
		return nil, err
	}
	invalidateOrderScope(ctx, ownerID)
	change.record(ctx, orderLine{
		action: poshistory.ActionOrderSplit,
		key:    eventKey(poshistory.ActionOrderSplit, orderID, ids),
		before: stateOf(change.order),
		after:  splitState{orderState: stateAfter(ctx, change), IntoOrderIDs: ids},
	})
	return ids, nil
}

func (s *Service) ApplyDiscount(ctx context.Context, ownerID, staffID int64, input domain.DiscountInput) error {
	if err := domain.ValidateDiscountInput(input); err != nil {
		return err
	}
	reason, note, err := domain.CleanReason(input.Reason, input.Note)
	if err != nil {
		return err
	}
	input.Reason, input.Note = reason, note
	change, err := s.beginOrderChange(ctx, ownerID, input.OrderID)
	if err != nil {
		return err
	}
	if err := s.repo.ApplyDiscount(ctx, ownerID, staffID, input); err != nil {
		return err
	}
	invalidateOrderScope(ctx, ownerID)
	change.record(ctx, orderLine{
		action: poshistory.ActionOrderDiscounted,
		key:    eventKey(poshistory.ActionOrderDiscounted, input.OrderID, occurrence()),
		reason: input.Reason,
		note:   input.Note,
		before: stateOf(change.order),
		after: discountState{
			orderState:    stateAfter(ctx, change),
			DiscountType:  discountType(input.DiscountType),
			DiscountValue: input.DiscountValue,
		},
	})
	return nil
}

// VoidOrder voids an order for reason, with the cashier's note when they
// gave one.
func (s *Service) VoidOrder(ctx context.Context, ownerID, orderID int64, reason, note string) error {
	reason, note, err := domain.CleanReason(reason, note)
	if err != nil {
		return err
	}
	change, err := s.beginOrderChange(ctx, ownerID, orderID)
	if err != nil {
		return err
	}
	if err := s.repo.VoidOrder(ctx, ownerID, orderID, reason); err != nil {
		return err
	}
	// An order voids once: a repeated void writes no second line.
	change.record(ctx, orderLine{
		action: poshistory.ActionOrderVoided,
		key:    eventKey(poshistory.ActionOrderVoided, orderID, "once"),
		reason: reason,
		note:   note,
		before: stateOf(change.order),
		after:  stateAfter(ctx, change),
	})

	wsbus.Publish(wsbus.Event{
		Topic:    businessTopic(ownerID),
		Type:     "pos:order:voided",
		EntityID: orderID,
	})

	invalidateOrderScope(ctx, ownerID)
	s.observe(ctx, ownerID, orderID)
	return nil
}

func (s *Service) HoldOrder(ctx context.Context, ownerID, orderID int64, reason string) error {
	if err := s.repo.HoldOrder(ctx, ownerID, orderID, reason); err != nil {
		return err
	}
	invalidateOrderScope(ctx, ownerID)
	wsbus.Publish(wsbus.Event{
		Topic:    businessTopic(ownerID),
		Type:     "pos:order:updated",
		EntityID: orderID,
	})
	s.observe(ctx, ownerID, orderID)
	return nil
}

func (s *Service) ListHeldOrders(ctx context.Context, ownerID int64) ([]domain.Order, error) {
	key := fmt.Sprintf("%s|held", cacheKeys.OrdersList(ownerID))
	return cacher.Of[[]domain.Order]().GetOrComputeSingle(ctx, key+"|domain=v2",
		func(ctx context.Context) ([]domain.Order, error) {
			return s.repo.ListHeldOrders(ctx, ownerID)
		},
		cacher.WithExpiry(ctx, ordersCacheTTL),
	)
}

func (s *Service) SendToKitchen(ctx context.Context, ownerID, orderID int64) error {
	order, err := s.repo.GetOrder(ctx, ownerID, orderID)
	if err != nil {
		return err
	}
	if order.Status != domain.OrderStatusPending && order.Status != domain.OrderStatusConfirmed {
		return errors.New("order is not in a sendable state")
	}
	if err := s.repo.UpdateOrderStatus(ctx, ownerID, orderID, domain.OrderStatusPreparing); err != nil {
		return err
	}
	invalidateOrderScope(ctx, ownerID)
	wsbus.Publish(wsbus.Event{
		Topic:    businessTopic(ownerID),
		Type:     "pos:order:preparing",
		EntityID: orderID,
	})
	s.observe(ctx, ownerID, orderID)
	return nil
}

func (s *Service) VoidOrderItem(ctx context.Context, ownerID, orderID, itemID int64) error {
	// Verify the order belongs to this owner before touching its items — the
	// item-level cancel isn't owner-scoped, so without this a caller could void
	// an item on another tenant's order. Mirrors TransferTable's guard.
	change, err := s.beginOrderChange(ctx, ownerID, orderID)
	if err != nil {
		return err
	}
	if err := s.repo.VoidOrderItem(ctx, ownerID, orderID, itemID); err != nil {
		return err
	}
	invalidateOrderScope(ctx, ownerID)
	change.record(ctx, itemVoidedLine(ctx, change, itemID))
	s.observe(ctx, ownerID, orderID)
	return nil
}

func (s *Service) TransferTable(ctx context.Context, ownerID, orderID, newTableID int64) error {
	change, err := s.beginOrderChange(ctx, ownerID, orderID)
	if err != nil {
		return err
	}
	order := change.order
	if order.Status == domain.OrderStatusPaid || order.Status == domain.OrderStatusVoided || order.Status == domain.OrderStatusCancelled {
		return domain.ErrOrderCannotBeTransferred
	}
	if err := s.repo.TransferTable(ctx, ownerID, orderID, order.TableID, newTableID); err != nil {
		return err
	}
	invalidateOrderScope(ctx, ownerID)
	change.record(ctx, orderLine{
		action: poshistory.ActionOrderMoved,
		key:    eventKey(poshistory.ActionOrderMoved, orderID, occurrence()),
		before: s.tableState(ctx, ownerID, order, order.TableID),
		after:  s.tableState(ctx, ownerID, order, newTableID),
	})
	return nil
}

// ─── Paddle billing ─────────────────────────────────────────────────────────

// CreatePaddlePayment creates a Paddle transaction for the given order and
// persists the returned transaction id on the order row. The actual transition
// to status=paid happens when the matching transaction.completed webhook
// arrives — not here.
func (s *Service) CreatePaddlePayment(ctx context.Context, ownerID, orderID int64, customerEmail, currency string) (PaddlePaymentResult, error) {
	order, err := s.repo.GetOrder(ctx, ownerID, orderID)
	if err != nil {
		return PaddlePaymentResult{}, err
	}
	if order == nil {
		return PaddlePaymentResult{}, domain.ErrOrderNotFound
	}
	if order.PaymentStatus == domain.PaymentStatus("paid") {
		return PaddlePaymentResult{}, errors.New("order already paid")
	}

	amountMinor := int64(math.Round(order.Total * 100))
	if amountMinor <= 0 {
		return PaddlePaymentResult{}, errors.New("order total must be positive")
	}
	if currency == "" {
		currency = "USD"
	}

	// Bind the idempotency key to the full request body: a static per-order
	// key would make Paddle reject (or replay) a legitimately re-issued
	// checkout after the amount, currency, or email changed, while retries
	// of an identical body still dedupe.
	result, err := paddle.CreatePOSTransaction(ctx, paddle.POSPaymentRequest{
		OwnerID:        ownerID,
		OrderID:        orderID,
		AmountMinor:    amountMinor,
		Currency:       currency,
		CustomerEmail:  customerEmail,
		Description:    "POS order " + order.OrderNumber,
		IdempotencyKey: fmt.Sprintf("order:%d:%d:%s:%s:%s", orderID, ownerID, currency, customerEmail, strconv.FormatInt(amountMinor, 10)),
	})
	if err != nil {
		return PaddlePaymentResult{}, err
	}

	if setErr := s.repo.SetPaddleTransactionID(ctx, ownerID, orderID, result.TransactionID); setErr != nil {
		return PaddlePaymentResult{}, setErr
	}

	return PaddlePaymentResult{
		TransactionID: result.TransactionID,
		CheckoutURL:   result.CheckoutURL,
	}, nil
}

// HandlePaddleTransactionCompleted marks the matching order as paid. Uses the
// pos_paddle_events_processed table to dedupe repeat deliveries.
func (s *Service) HandlePaddleTransactionCompleted(ctx context.Context, txID, eventType string) error {
	if txID == "" {
		return errors.New("paddle transaction id required")
	}

	processed, err := s.repo.IsPaddleEventProcessed(ctx, txID)
	if err != nil {
		return err
	}
	if processed {
		return nil
	}

	orderID, ownerID, getErr := s.repo.GetOrderIDByPaddleTx(ctx, txID)
	if getErr != nil {
		return getErr
	}

	affected, markErr := s.repo.MarkOrderPaidByPaddleTx(ctx, txID)
	if markErr != nil {
		return markErr
	}

	if err := s.repo.RecordPaddleEventProcessed(ctx, txID, eventType, ownerID); err != nil {
		return err
	}
	if affected > 0 {
		s.syncOrderStock(ctx, ownerID, orderID, poscontract.OrderPaidType)
	}
	s.observe(ctx, ownerID, orderID)
	return nil
}

// ─── Dashboard ───────────────────────────────────────────────────────────────

func (s *Service) GetDashboardStats(ctx context.Context, ownerID int64) (domain.DashboardStats, error) {
	key := fmt.Sprintf("%s|dashboard", cacheKeys.OrdersList(ownerID))
	return cacher.Of[domain.DashboardStats]().GetOrComputeSingle(ctx, key+"|domain=v2",
		func(ctx context.Context) (domain.DashboardStats, error) {
			return s.repo.GetDashboardStats(ctx, ownerID)
		},
		cacher.WithExpiry(ctx, ordersCacheTTL),
	)
}

// ─── Public Online Ordering ──────────────────────────────────────────────────

type PublicOrderItemInput struct {
	MenuItemID int64
	Name       string
	Quantity   float64
	UnitPrice  float64
	Notes      string
}

type PublicOrderInput struct {
	LocationID      int64
	TableID         int64
	FulfillmentMode string
	DeliveryAddress string
	CurrencyCode    string
	LoyaltyPhone    string
	CRMOptIn        bool
	CustomerName    string
	CustomerPhone   string
	CustomerEmail   string
	Notes           string
	Items           []PublicOrderItemInput
}

func (s *Service) CreatePublicOrder(ctx context.Context, ownerID int64, input PublicOrderInput) (PublicOrderResult, error) {
	if ownerID == 0 {
		return PublicOrderResult{}, errors.New("owner_id is required")
	}
	if len(input.Items) == 0 {
		return PublicOrderResult{}, errors.New("order must have at least one item")
	}
	for i, item := range input.Items {
		if item.MenuItemID <= 0 {
			return PublicOrderResult{}, fmt.Errorf("item[%d]: menu_item_id is required", i)
		}
		if item.Quantity <= 0 {
			return PublicOrderResult{}, fmt.Errorf("item[%d]: quantity must be positive", i)
		}
	}

	if s.publicOrderTenancyValidator != nil {
		if err := s.publicOrderTenancyValidator(ctx, ownerID, input.LocationID, input.TableID); err != nil {
			return PublicOrderResult{}, err
		}
	}

	enabled, err := s.repo.IsOnlineOrderingEnabled(ctx, ownerID)
	if err != nil {
		return PublicOrderResult{}, fmt.Errorf("check online ordering entitlement: %w", err)
	}
	if !enabled {
		return PublicOrderResult{}, errors.New("online ordering is not enabled")
	}

	items := make([]domain.OrderItemInput, 0, len(input.Items))
	requestedQtyByItem := make(map[int64]float64, len(input.Items))
	itemNameByID := make(map[int64]string, len(input.Items))
	itemOrder := make([]int64, 0, len(input.Items))
	for i, it := range input.Items {
		item, err := s.repo.GetPublicMenuItem(ctx, ownerID, it.MenuItemID)
		if err != nil {
			if errors.Is(err, domain.ErrPublicMenuItemNotFound) {
				return PublicOrderResult{}, fmt.Errorf("item[%d]: %w", i, domain.ErrPublicMenuItemNotFound)
			}
			return PublicOrderResult{}, fmt.Errorf("load menu item: %w", err)
		}
		if s.branchItemPriceResolver != nil {
			visible, hasOverride, priceOverride, ovErr := s.branchItemPriceResolver(ctx, ownerID, input.LocationID, it.MenuItemID)
			if ovErr != nil {
				return PublicOrderResult{}, fmt.Errorf("resolve branch menu item: %w", ovErr)
			}
			if !visible {
				return PublicOrderResult{}, fmt.Errorf("item[%d]: menu item is not available at this branch: %w", i, domain.ErrPublicMenuItemNotFound)
			}
			if hasOverride && priceOverride >= 0 {
				item.UnitPrice = priceOverride
			}
		}
		item.Quantity = it.Quantity
		item.Notes = it.Notes
		items = append(items, item)
		if _, seen := requestedQtyByItem[it.MenuItemID]; !seen {
			itemOrder = append(itemOrder, it.MenuItemID)
			itemNameByID[it.MenuItemID] = item.Name
		}
		requestedQtyByItem[it.MenuItemID] += it.Quantity
	}

	if s.productStockReader != nil {
		for _, menuItemID := range itemOrder {
			trackInventory, allowBackorder, available, stockErr := s.productStockReader(ctx, ownerID, menuItemID)
			if stockErr != nil {
				return PublicOrderResult{}, fmt.Errorf("check menu item stock: %w", stockErr)
			}
			if trackInventory && !allowBackorder && available < requestedQtyByItem[menuItemID] {
				return PublicOrderResult{}, fmt.Errorf("%w: %s", domain.ErrInsufficientStock, itemNameByID[menuItemID])
			}
		}
	}

	notes := input.Notes
	if input.DeliveryAddress != "" {
		if notes != "" {
			notes += "\n"
		}
		notes += "Delivery address: " + input.DeliveryAddress
	}
	if input.CurrencyCode != "" {
		if notes != "" {
			notes += "\n"
		}
		notes += "Display currency: " + input.CurrencyCode
	}

	// The order number is generated inside the insert transaction, not here:
	// counting on a separate connection let two simultaneous checkouts pick
	// the same number and the loser of uq_pos_orders_number lost the order.
	orderID, orderNumber, err := s.repo.CreatePublicOrder(
		ctx,
		ownerID,
		input.LocationID,
		input.TableID,
		input.FulfillmentMode,
		"",
		input.CustomerName,
		input.CustomerPhone,
		notes,
		items,
	)
	if err != nil {
		return PublicOrderResult{}, fmt.Errorf("create public order: %w", err)
	}

	invalidateOrderScope(ctx, ownerID)

	// A menu order lands as pending and waits for staff to accept it. Without
	// this event the POS only noticed it on a manual refresh or the next poll.
	wsbus.Publish(wsbus.Event{
		Topic:    businessTopic(ownerID),
		Type:     "pos:order:created",
		EntityID: orderID,
	})

	publicToken := uuid.NewString()
	cacher.Of[string]().Put(ctx, publicOrderTokenCacheKey(ownerID, orderID), publicToken,
		cacher.WithExpiry(ctx, publicOrderTokenTTL),
	)

	pagerToken := ""
	if s.publicOrderPager != nil {
		pagerToken = s.publicOrderPager(ctx, ownerID, orderID, input.FulfillmentMode)
	}

	if s.publicOrderHook != nil {
		totals := domain.ComputeTotals(items)
		phone := input.LoyaltyPhone
		if phone == "" {
			phone = input.CustomerPhone
		}
		s.publicOrderHook(ctx, ownerID, input.LocationID, input.TableID, orderID, orderNumber, input.FulfillmentMode, input.CustomerName, phone, input.CustomerEmail, input.CRMOptIn, totals.Total)
	}

	return PublicOrderResult{OrderID: orderID, OrderNumber: orderNumber, PublicToken: publicToken, PagerToken: pagerToken}, nil
}

// PublicOrderResult is what a menu checkout gets back.
type PublicOrderResult struct {
	OrderID     int64
	OrderNumber string
	// PublicToken reads the order's status; PagerToken follows its Rennili
	// ticket, "" when the venue does not page this kind of order.
	PublicToken string
	PagerToken  string
}

func (s *Service) GetPublicOrderStatus(ctx context.Context, businessID, orderID int64, publicToken string) (string, string, error) {
	if businessID <= 0 {
		return "", "", errors.New("business_id is required")
	}

	cachedToken, found := cacher.Of[string]().Get(ctx, publicOrderTokenCacheKey(businessID, orderID))
	if !found || subtle.ConstantTimeCompare([]byte(cachedToken), []byte(publicToken)) != 1 {
		return "", "", domain.ErrOrderNotFound
	}

	return s.repo.GetPublicOrderStatus(ctx, businessID, orderID)
}

func publicOrderTokenCacheKey(businessID, orderID int64) string {
	return fmt.Sprintf("pos:public-order-token:%d:%d", businessID, orderID)
}
