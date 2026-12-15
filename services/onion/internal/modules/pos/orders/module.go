package orders

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"net/http"
	"time"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/pos/orders/internal/api"
	"github.com/voxire/onion/internal/modules/pos/orders/internal/application"
	"github.com/voxire/onion/internal/modules/pos/orders/internal/domain"
	moduleinfra "github.com/voxire/onion/internal/modules/pos/orders/internal/infrastructure"
	"github.com/voxire/onion/internal/modules/pos/settings"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/currency"
	"github.com/voxire/onion/internal/platform/eventbus"
	"github.com/voxire/onion/internal/platform/poshistory"
	"github.com/voxire/onion/internal/platform/posoperator"
	serverHttp "github.com/voxire/onion/internal/platform/server/http"
	posdashboardv1 "github.com/voxire/voxie/gen/go/pos/dashboard/v1"
	posordersdiscountsv1 "github.com/voxire/voxie/gen/go/pos/orders/discounts/v1"
	posordersholdsv1 "github.com/voxire/voxie/gen/go/pos/orders/holds/v1"
	posordersitemsv1 "github.com/voxire/voxie/gen/go/pos/orders/items/v1"
	posorderspaymentsv1 "github.com/voxire/voxie/gen/go/pos/orders/payments/v1"
	posordersrefundsv1 "github.com/voxire/voxie/gen/go/pos/orders/refunds/v1"
	posorderssplitv1 "github.com/voxire/voxie/gen/go/pos/orders/splits/v1"
	posordersv1 "github.com/voxire/voxie/gen/go/pos/orders/v1"
)

type Module struct {
	service    *application.Service
	repository *moduleinfra.Repository
}

func NewModule(ctx context.Context, db *sql.DB) *Module {
	settings := settings.NewService(ctx, db)
	repository := moduleinfra.NewRepository(db)
	return &Module{
		service:    application.NewService(repository, settings),
		repository: repository,
	}
}

// WithOrderHistory makes order changes (voids, refunds, discounts, splits, moves
// and reopens) write History lines naming the PIN employee who made them, or
// the device account when the request carries no PIN token.
func (m *Module) WithOrderHistory(recorder poshistory.Recorder, gate *posoperator.Gate) *Module {
	m.service.WithOrderHistory(recorder, func(ctx context.Context, businessID, locationID int64) (application.Actor, error) {
		actor, _, err := gate.Identify(ctx, authPkg.DeviceCtx(ctx).User, businessID, locationID, posoperator.TokenFrom(ctx), time.Time{})
		if err != nil {
			return application.Actor{}, err
		}
		return application.Actor{EmployeeID: actor.EmployeeID, RecorderID: actor.RecorderID, PosUserID: actor.PosUserID}, nil
	})
	return m
}

func (m *Module) WithSalesProductReader(read func(context.Context, int64, int64) (string, string, string, string, error)) *Module {
	m.repository.WithSalesProductReader(read)
	return m
}

func (m *Module) WithOnlineOrderingReader(read func(context.Context, int64) (bool, error)) *Module {
	m.repository.WithOnlineOrderingReader(read)
	return m
}

func (m *Module) WithCustomerExistsReader(read func(context.Context, int64, int64) (bool, error)) *Module {
	m.repository.WithCustomerExistsReader(read)
	return m
}

// WithBaseCurrencyReader supplies the business base currency, which an order
// on account is charged in when its location has none.
func (m *Module) WithBaseCurrencyReader(read func(context.Context, int64) (string, error)) *Module {
	m.repository.WithBaseCurrencyReader(read)
	return m
}

// SetAccountCharger connects orders put on account to the customer's account,
// which Finance keeps. Finance implements the port; neither module imports the
// other.
func (m *Module) SetAccountCharger(charger poscontract.AccountCharger) {
	m.service.WithAccountCharger(charger, m.repository.GetOrderCharge)
}

func (m *Module) WithPublicOrderHook(fn application.PublicOrderHook) *Module {
	m.service.WithPublicOrderHook(fn)
	return m
}

func (m *Module) WithPaymentRedirectResolver(fn application.PaymentRedirectResolver) *Module {
	m.service.WithPaymentRedirectResolver(fn)
	return m
}

func (m *Module) WithBranchItemPriceResolver(fn application.BranchItemPriceResolver) *Module {
	m.service.WithBranchItemPriceResolver(fn)
	return m
}

func (m *Module) WithPublicOrderTenancyValidator(fn application.PublicOrderTenancyValidator) *Module {
	m.service.WithPublicOrderTenancyValidator(fn)
	return m
}

// WithCurrencyQuotes lets a sale be paid and given change in any currency
// the business accepts, at its rates.
func (m *Module) WithCurrencyQuotes(quotes currency.QuoteReader) *Module {
	m.service.WithCurrencyQuotes(quotes)
	return m
}

// WithHistory records a sale's flagged exchange rates in the POS History.
func (m *Module) WithHistory(history poshistory.Recorder) *Module {
	m.service.WithHistory(history)
	return m
}

func (m *Module) WithProductStockReader(fn application.ProductStockReader) *Module {
	m.service.WithProductStockReader(fn)
	return m
}

func (m *Module) CountOrdersCreatedBetween(ctx context.Context, businessID int64, from, to time.Time) (int64, error) {
	return m.repository.CountOrdersCreatedBetween(ctx, businessID, from, to)
}

func (m *Module) RegisterAPI(mux *http.ServeMux) {
	register := func(err error, label string) {
		if err != nil {
			panic(fmt.Errorf("register %s: %w", label, err))
		}
	}

	register(posdashboardv1.RegisterDashboardServiceServer(
		api.NewDashboardAPI(m.service),
		posdashboardv1.WithMux(mux),
	), "POS dashboard service")

	register(posordersv1.RegisterOrderServiceServer(
		api.NewOrderAPI(m.service),
		posordersv1.WithMux(mux),
		posordersv1.WithErrorWriter(func(w http.ResponseWriter, r *http.Request, e *posordersv1.ServerError) {
			status, _, message, _, violations, cause := e.Parts()
			serverHttp.WriteContractError(w, r, status, message, violations, cause)
		}),
	), "POS order service")

	register(posorderspaymentsv1.RegisterOrderPaymentServiceServer(
		api.NewPaymentAPI(m.service),
		posorderspaymentsv1.WithMux(mux),
	), "POS order payment service")

	register(posordersrefundsv1.RegisterOrderRefundServiceServer(
		api.NewRefundAPI(m.service),
		posordersrefundsv1.WithMux(mux),
	), "POS order refund service")

	register(posorderssplitv1.RegisterOrderSplitServiceServer(
		api.NewSplitAPI(m.service),
		posorderssplitv1.WithMux(mux),
	), "POS order split service")

	register(posordersdiscountsv1.RegisterOrderDiscountServiceServer(
		api.NewDiscountAPI(m.service),
		posordersdiscountsv1.WithMux(mux),
	), "POS order discount service")

	register(posordersholdsv1.RegisterOrderHoldServiceServer(
		api.NewHoldAPI(m.service),
		posordersholdsv1.WithMux(mux),
	), "POS order hold service")

	register(posordersitemsv1.RegisterOrderItemServiceServer(
		api.NewItemAPI(m.service),
		posordersitemsv1.WithMux(mux),
	), "POS order item service")
}

func (m *Module) RegisterRoutes(ctx context.Context, router serverHttp.LegacyRouter, _ ...interface{}) {
	api.RegisterRoutes(ctx, router, m.service)
}

func (m *Module) GetAnonymousRoutes() []string {
	return []string{
		"/pos/payments/webhook",
		"/pos/orders/v1/orders/public",
		"/pos/orders/v1/orders/{order_id}/public-status",
		"/pos/ws",
	}
}

// WithStockEventHook runs after a paid or refunded order commits so ERP
// inventory reflects POS sales immediately while pos_outbox remains the
// durable retry path.
func (m *Module) WithStockEventHook(fn func(ctx context.Context, event eventbus.Event) error) *Module {
	m.service.WithStockEventHook(fn)
	return m
}

// WithOrderObserver tells fn about every change that can move an order's status.
func (m *Module) WithOrderObserver(fn func(ctx context.Context, businessID, orderID int64)) *Module {
	m.service.WithOrderObserver(fn)
	return m
}

// WithPublicOrderPager lets a menu checkout open what follows its order, and
// hand the customer its token.
func (m *Module) WithPublicOrderPager(fn func(ctx context.Context, businessID, orderID int64, fulfillmentMode string) string) *Module {
	m.service.WithPublicOrderPager(fn)
	return m
}

// OrderSnapshot reads an order of the business for a module that follows its
// status; poscontract.ErrOrderNotFound for another business's or none.
func (m *Module) OrderSnapshot(ctx context.Context, businessID, orderID int64) (poscontract.OrderSnapshot, error) {
	// Straight from storage: the order cache is invalidated asynchronously, and
	// this read follows a change by a moment.
	order, err := m.repository.GetOrder(ctx, businessID, orderID)
	if errors.Is(err, domain.ErrOrderNotFound) || err == nil && order == nil {
		return poscontract.OrderSnapshot{}, poscontract.ErrOrderNotFound
	}
	if err != nil {
		return poscontract.OrderSnapshot{}, err
	}
	snapshot := poscontract.OrderSnapshot{
		ID:            order.ID,
		LocationID:    order.LocationID,
		Number:        order.OrderNumber,
		Status:        string(order.Status),
		PaymentStatus: string(order.PaymentStatus),
	}
	for _, item := range order.Items {
		snapshot.ItemStatuses = append(snapshot.ItemStatuses, string(item.Status))
		if item.MenuItemID > 0 {
			snapshot.MenuItemIDs = append(snapshot.MenuItemIDs, item.MenuItemID)
		}
	}
	return snapshot, nil
}

// SetOrderStatus moves an order of the business the way Portal Orders does;
// poscontract.ErrOrderStatusRejected for a status that needs its own flow.
func (m *Module) SetOrderStatus(ctx context.Context, businessID, orderID int64, status string) error {
	err := m.service.UpdateOrderStatus(ctx, businessID, orderID, domain.OrderStatus(status))
	switch {
	case errors.Is(err, domain.ErrOrderNotFound):
		return poscontract.ErrOrderNotFound
	case errors.Is(err, domain.ErrInvalidOrderStatus), errors.Is(err, domain.ErrOrderStatusRequiresWorkflow):
		return poscontract.ErrOrderStatusRejected
	}
	return err
}
