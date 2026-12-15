package application

import (
	"context"
	"errors"
	"strconv"
	"time"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/pos/orders/internal/domain"
	"github.com/voxire/onion/internal/modules/pos/settings"
	cacheInvalidate "github.com/voxire/onion/internal/platform/cache/invalidate"
	cacheKeys "github.com/voxire/onion/internal/platform/cache/keys"
	"github.com/voxire/onion/internal/platform/currency"
	"github.com/voxire/onion/internal/platform/eventbus"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/pagination"
	"github.com/voxire/onion/internal/platform/poshistory"
	"github.com/voxire/onion/internal/platform/wsbus"
)

const ordersCacheTTL = 30 * time.Second

const publicOrderTokenTTL = 30 * 24 * time.Hour

// businessTopic builds the wsbus topic for a business without the reflection
// and format-parsing overhead of fmt.Sprintf; it runs on every order mutation.
func businessTopic(businessID int64) string {
	return "business:" + strconv.FormatInt(businessID, 10)
}

func invalidateOrderScope(ctx context.Context, ownerID int64) {
	cacheInvalidate.InvalidateAsync(ctx, cacheKeys.InvalidateOrder, strconv.FormatInt(ownerID, 10))
}

// PaddlePaymentResult mirrors paddle.POSPaymentResult for the service surface.
type PaddlePaymentResult struct {
	TransactionID string
	CheckoutURL   string
}

// PublicOrderHook is invoked after a public menu order lands in POS (stamps, webhooks, CRM).
type PublicOrderHook func(ctx context.Context, businessID, locationID, tableID, orderID int64, orderNumber, fulfillmentMode, customerName, customerPhone, customerEmail string, crmOptIn bool, total float64)

// StockEventHook runs after a paid or refunded order commits so inventory is
// updated immediately; failures are logged and retried asynchronously via the
// pos_outbox eventbus worker.
type StockEventHook func(ctx context.Context, event eventbus.Event) error

// OrderObserver hears about every change that can move an order's status, after
// it is stored. It must not fail the change, so it returns nothing.
type OrderObserver func(ctx context.Context, businessID, orderID int64)

// PublicOrderPager opens what follows a menu checkout's order for its customer
// (a Rennili ticket) and returns its token, "" for none.
type PublicOrderPager func(ctx context.Context, businessID, orderID int64, fulfillmentMode string) string

// PaymentRedirectResolver resolves an optional third-party payment redirect URL for a branch.
type PaymentRedirectResolver func(ctx context.Context, businessID, locationID int64) string

// BranchItemPriceResolver resolves branch visibility and optional price override for a menu item.
type BranchItemPriceResolver func(ctx context.Context, businessID, locationID, menuItemID int64) (visible bool, hasPriceOverride bool, priceOverride float64, err error)

// PublicOrderTenancyValidator verifies that locationID and tableID belong to businessID.
type PublicOrderTenancyValidator func(ctx context.Context, businessID, locationID, tableID int64) error

// ProductStockReader checks whether an ERP product tracks inventory and how many units are available.
type ProductStockReader func(ctx context.Context, businessID, productID int64) (trackInventory, allowBackorder bool, available float64, err error)

type Service struct {
	repo                        repository
	settings                    settingsReader
	publicOrderHook             PublicOrderHook
	paymentRedirectResolver     PaymentRedirectResolver
	branchItemPriceResolver     BranchItemPriceResolver
	publicOrderTenancyValidator PublicOrderTenancyValidator
	productStockReader          ProductStockReader
	orderObserver               OrderObserver
	publicOrderPager            PublicOrderPager
	stockEventHook              StockEventHook
	quotes                      currency.QuoteReader
	accountCharger              poscontract.AccountCharger
	orderCharge                 OrderChargeReader
	history                     poshistory.Recorder
	resolveActor                ActorResolver
}

// OrderChargeReader reads what a customer owes for an order put on account.
type OrderChargeReader func(ctx context.Context, businessID, orderID int64) (poscontract.ChargedOrder, error)

// WithAccountCharger lets an order put on account reach the customer's
// account at once, instead of with the next pass over the order's fact.
func (s *Service) WithAccountCharger(charger poscontract.AccountCharger, read OrderChargeReader) *Service {
	s.accountCharger = charger
	s.orderCharge = read
	return s
}

func NewService(repo repository, settings settingsReader) *Service {
	return &Service{repo: repo, settings: settings}
}

func (s *Service) WithPublicOrderHook(fn PublicOrderHook) *Service {
	s.publicOrderHook = fn
	return s
}

func (s *Service) WithOrderObserver(fn OrderObserver) *Service {
	s.orderObserver = fn
	return s
}

func (s *Service) WithPublicOrderPager(fn PublicOrderPager) *Service {
	s.publicOrderPager = fn
	return s
}

func (s *Service) WithStockEventHook(fn StockEventHook) *Service {
	s.stockEventHook = fn
	return s
}

func (s *Service) syncOrderStock(ctx context.Context, businessID, orderID int64, eventType string) {
	if s.stockEventHook == nil || businessID <= 0 || orderID <= 0 {
		return
	}
	order, err := s.repo.GetOrder(ctx, businessID, orderID)
	if err != nil {
		logger.Ctx(ctx).Error("POS stock sync failed to load order; worker outbox will retry",
			logger.Any("business_id", businessID),
			logger.Any("order_id", orderID),
			logger.String("event_type", eventType),
			logger.Error(err))
		return
	}
	if eventType == poscontract.OrderRefundedType && order.PaymentStatus != domain.PaymentStatusRefunded {
		return
	}
	branchID := order.LocationID
	if branchID == 0 {
		branchID = order.BranchID
	}
	if branchID == 0 && order.SessionID > 0 {
		session, sessErr := s.repo.GetSessionByID(ctx, businessID, order.SessionID)
		if sessErr != nil {
			logger.Ctx(ctx).Error("POS stock sync failed to resolve session location; worker outbox will retry",
				logger.Any("business_id", businessID),
				logger.Any("order_id", orderID),
				logger.Any("session_id", order.SessionID),
				logger.String("event_type", eventType),
				logger.Error(sessErr))
			return
		}
		if session != nil {
			branchID = session.LocationID
		}
	}
	payload := poscontract.PaidOrder{
		BranchID: branchID,
		Items:    make([]poscontract.OrderItem, 0, len(order.Items)),
	}
	for _, item := range order.Items {
		if item.MenuItemID <= 0 || item.Status == domain.ItemStatusCancelled || item.Quantity <= 0 {
			continue
		}
		payload.Items = append(payload.Items, poscontract.OrderItem{
			ProductID: item.MenuItemID,
			Quantity:  item.Quantity,
		})
	}
	if len(payload.Items) == 0 {
		return
	}
	if err := s.stockEventHook(ctx, eventbus.Event{
		BusinessID:  businessID,
		Type:        eventType,
		SubjectType: "pos_order",
		SubjectID:   orderID,
		Payload:     payload,
	}); err != nil {
		logger.Ctx(ctx).Error("POS stock sync failed after commit; worker outbox will retry",
			logger.Any("business_id", businessID),
			logger.Any("order_id", orderID),
			logger.Any("branch_id", branchID),
			logger.String("event_type", eventType),
			logger.Error(err))
	}
}

// observe tells the observer an order may have moved.
func (s *Service) observe(ctx context.Context, businessID, orderID int64) {
	if s.orderObserver != nil && orderID > 0 {
		s.orderObserver(ctx, businessID, orderID)
	}
}

func (s *Service) WithPaymentRedirectResolver(fn PaymentRedirectResolver) *Service {
	s.paymentRedirectResolver = fn
	return s
}

func (s *Service) WithBranchItemPriceResolver(fn BranchItemPriceResolver) *Service {
	s.branchItemPriceResolver = fn
	return s
}

func (s *Service) WithPublicOrderTenancyValidator(fn PublicOrderTenancyValidator) *Service {
	s.publicOrderTenancyValidator = fn
	return s
}

func (s *Service) WithProductStockReader(fn ProductStockReader) *Service {
	s.productStockReader = fn
	return s
}

func (s *Service) ResolvePaymentRedirectURL(ctx context.Context, businessID, locationID int64) string {
	if s.paymentRedirectResolver == nil {
		return ""
	}
	return s.paymentRedirectResolver(ctx, businessID, locationID)
}

func defaultOrderTypeForProfile(profile string) domain.OrderType {
	if profile == settings.ProfileRestaurant {
		return domain.OrderTypeDineIn
	}
	return domain.OrderTypeTakeaway
}

func (s *Service) defaultOrderType(ctx context.Context, businessID int64) domain.OrderType {
	if s.settings == nil || businessID <= 0 {
		return domain.OrderTypeTakeaway
	}
	profile, err := s.settings.GetProfile(ctx, businessID)
	if err != nil {
		logger.Ctx(ctx).Warn("failed to load POS settings for order type default",
			logger.Error(err),
			logger.Any("business_id", businessID),
		)
		return domain.OrderTypeTakeaway
	}
	return defaultOrderTypeForProfile(profile)
}

// ─── Locations ───────────────────────────────────────────────────────────────

func (s *Service) ListLocations(ctx context.Context, ownerID int64) ([]domain.Location, error) {
	return s.repo.ListLocations(ctx, ownerID)
}

func (s *Service) CreateLocation(ctx context.Context, ownerID int64, input domain.LocationInput) (int64, error) {
	if input.Name == "" {
		return 0, errors.New("location name is required")
	}

	return s.repo.CreateLocation(ctx, ownerID, input)
}

// ─── Tables ──────────────────────────────────────────────────────────────────

func (s *Service) ListTables(ctx context.Context, ownerID, locationID int64, status string) ([]domain.Table, error) {
	return s.repo.ListTables(ctx, ownerID, locationID, status)
}

func (s *Service) CreateTable(ctx context.Context, ownerID int64, input domain.TableInput) (int64, error) {
	if input.Name == "" {
		return 0, errors.New("table name is required")
	}

	if input.Capacity <= 0 {
		input.Capacity = 4
	}

	return s.repo.CreateTable(ctx, ownerID, input)
}

func (s *Service) UpdateTable(ctx context.Context, ownerID int64, input domain.TableInput) error {
	if input.ID == 0 {
		return errors.New("table id is required")
	}

	if input.Name == "" {
		return errors.New("table name is required")
	}

	return s.repo.UpdateTable(ctx, ownerID, input)
}

func (s *Service) UpdateTableStatus(ctx context.Context, ownerID, tableID int64, status domain.TableStatus) error {
	if tableID == 0 {
		return errors.New("table id is required")
	}

	if err := s.repo.UpdateTableStatus(ctx, ownerID, tableID, status); err != nil {
		return err
	}

	wsbus.Publish(wsbus.Event{
		Topic:    businessTopic(ownerID),
		Type:     "pos:table:status",
		EntityID: tableID,
	})

	return nil
}

func (s *Service) DeleteTable(ctx context.Context, ownerID, tableID int64) error {
	if tableID == 0 {
		return errors.New("table id is required")
	}

	return s.repo.DeleteTable(ctx, ownerID, tableID)
}

// ─── Sessions ─────────────────────────────────────────────────────────────────

func (s *Service) GetCurrentOpenSession(ctx context.Context, ownerID, staffID int64) (*domain.Session, error) {
	return s.repo.GetCurrentOpenSession(ctx, ownerID, staffID)
}

func (s *Service) ListSessions(ctx context.Context, ownerID, locationID int64, dateFrom, dateTo string) ([]domain.Session, error) {
	return s.repo.ListSessions(ctx, ownerID, locationID, dateFrom, dateTo)
}

func (s *Service) OpenSession(ctx context.Context, ownerID, staffID int64, input domain.OpenSessionInput) (int64, error) {
	existing, err := s.repo.GetCurrentOpenSession(ctx, ownerID, staffID)
	if err != nil {
		return 0, err
	}

	if existing != nil {
		return 0, domain.ErrSessionAlreadyOpen
	}

	return s.repo.OpenSession(ctx, ownerID, staffID, input.LocationID, input.OpeningCash)
}

// ─── Orders ──────────────────────────────────────────────────────────────────

func (s *Service) ListOrders(ctx context.Context, ownerID, sessionID int64, status, dateFrom, dateTo string) ([]domain.Order, error) {
	orders, _, _, err := s.ListOrdersPage(ctx, ownerID, sessionID, status, dateFrom, dateTo, "", 1, 500)
	return orders, err
}

var ordersPagePolicy = pagination.Policy{
	DefaultPageSize: 50,
	MaxPageSize:     500,
	MaxOffset:       10000,
}
