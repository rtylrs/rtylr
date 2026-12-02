package application

import (
	"context"
	"strconv"
	"strings"
	"time"

	"github.com/voxire/onion/internal/modules/pos/kds/internal/domain"
	"github.com/voxire/onion/internal/platform/cache/cacher"
	cacheKeys "github.com/voxire/onion/internal/platform/cache/keys"
	"github.com/voxire/onion/internal/platform/wsbus"
)

// KDS active orders are kitchen tickets — extremely time-sensitive. The TTL
// is intentionally short and any item-status mutation also invalidates the
// scope explicitly.
const kdsCacheTTL = 10 * time.Second

const kdsScope = "pos_kds"

type repository interface {
	ListActiveOrders(ctx context.Context, businessID int64) ([]domain.KDSOrder, error)
	// UpdateItemStatus and UpdateItemStatusByItemID return the order the item belongs to.
	UpdateItemStatus(ctx context.Context, input domain.UpdateItemStatusInput) (int64, error)
	UpdateItemStatusByItemID(ctx context.Context, businessID, itemID int64, status string) (int64, error)
}

// OrderObserver hears about every kitchen change that can move an order's
// status, after it is stored.
type OrderObserver func(ctx context.Context, businessID, orderID int64)

type Service struct {
	repo     repository
	observer OrderObserver
}

func (s *Service) WithOrderObserver(fn OrderObserver) *Service {
	s.observer = fn
	return s
}

func (s *Service) observe(ctx context.Context, businessID, orderID int64) {
	if s.observer != nil && orderID > 0 {
		s.observer(ctx, businessID, orderID)
	}
}

func NewService(_ context.Context, repo repository) *Service {
	return &Service{repo: repo}
}

func invalidateKDSScope(ctx context.Context, businessID int64) {
	cacher.InvalidateScope(ctx, cacheKeys.ScopedPrefix(kdsScope, businessID))
	cacher.InvalidateScope(ctx, cacheKeys.OrdersList(businessID))
}

func (s *Service) ListActiveOrders(ctx context.Context, businessID int64) ([]domain.KDSOrder, error) {
	return cacher.Of[[]domain.KDSOrder]().GetOrComputeSingle(ctx,
		cacheKeys.Scoped(kdsScope, businessID, "active|domain=v2"),
		func(ctx context.Context) ([]domain.KDSOrder, error) {
			return s.repo.ListActiveOrders(ctx, businessID)
		},
		cacher.WithExpiry(ctx, kdsCacheTTL),
	)
}

// ListActiveOrdersByStation returns active KDS orders routed to the given station.
// When station is empty, returns all active orders. Matching is a case-insensitive
// substring match against the order kitchen_notes field until a dedicated station
// column is added to the schema.
func (s *Service) ListActiveOrdersByStation(ctx context.Context, businessID int64, station string) ([]domain.KDSOrder, error) {
	orders, err := s.ListActiveOrders(ctx, businessID)
	if err != nil {
		return nil, err
	}
	if station == "" {
		return orders, nil
	}
	needle := strings.ToLower(strings.TrimSpace(station))
	filtered := make([]domain.KDSOrder, 0, len(orders))
	for _, o := range orders {
		if strings.Contains(strings.ToLower(o.KitchenNotes), needle) {
			filtered = append(filtered, o)
		}
	}
	return filtered, nil
}

func (s *Service) UpdateItemStatus(ctx context.Context, input domain.UpdateItemStatusInput) error {
	orderID, err := s.repo.UpdateItemStatus(ctx, input)
	if err != nil {
		return err
	}
	defer s.observe(ctx, input.BusinessID, orderID)
	invalidateKDSScope(ctx, input.BusinessID)
	wsbus.Publish(wsbus.Event{
		Topic:    "business:" + strconv.FormatInt(input.BusinessID, 10),
		Type:     "pos:kds:item:updated",
		EntityID: input.ItemID,
	})
	if input.OrderID > 0 {
		wsbus.Publish(wsbus.Event{
			Topic:    "business:" + strconv.FormatInt(input.BusinessID, 10),
			Type:     "pos:order:updated",
			EntityID: input.OrderID,
		})
	}
	return nil
}

func (s *Service) UpdateItemStatusByItemID(ctx context.Context, businessID, itemID int64, status string) error {
	orderID, err := s.repo.UpdateItemStatusByItemID(ctx, businessID, itemID, status)
	if err != nil {
		return err
	}
	defer s.observe(ctx, businessID, orderID)
	invalidateKDSScope(ctx, businessID)
	wsbus.Publish(wsbus.Event{
		Topic:    "business:" + strconv.FormatInt(businessID, 10),
		Type:     "pos:kds:item:updated",
		EntityID: itemID,
	})
	return nil
}
