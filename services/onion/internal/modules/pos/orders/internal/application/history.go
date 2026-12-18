package application

import (
	"context"
	"encoding/json"
	"fmt"
	"strings"

	"github.com/google/uuid"

	"github.com/voxire/onion/internal/modules/pos/orders/internal/domain"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/poshistory"
)

// Actor is who changed an order: the employee, the account the device is
// signed in with, and the employee's roster row when a PIN token named them.
type Actor struct {
	EmployeeID int64
	RecorderID int64
	PosUserID  *int64
}

// ActorResolver says who is acting at a location: the PIN employee whose
// token the request carries, or the device account when it carries none. A
// token that is expired, forged or for another place is an error.
type ActorResolver func(ctx context.Context, businessID, locationID int64) (Actor, error)

// WithOrderHistory makes order changes write History lines, naming who made
// them. It shares the History recorder WithHistory sets for sale cash.
func (s *Service) WithOrderHistory(recorder poshistory.Recorder, resolve ActorResolver) *Service {
	s.history = recorder
	s.resolveActor = resolve
	return s
}

// orderChange is one change about to be made to an order. begin resolves who
// is making it before anything is written, so a bad PIN sign-in changes
// nothing; record then writes its line once the change is stored.
type orderChange struct {
	service *Service
	order   *domain.Order
	actor   Actor
	enabled bool
	// currency is what the order's amounts are in: its location's currency,
	// else the business base. Empty when it could not be read.
	currency string
}

// beginOrderChange loads the business's order and resolves the actor. With no
// History configured, or an order with no location (only ever before
// locations existed), the change goes ahead without a line.
func (s *Service) beginOrderChange(ctx context.Context, businessID, orderID int64) (*orderChange, error) {
	order, err := s.repo.GetOrder(ctx, businessID, orderID)
	if err != nil {
		return nil, err
	}
	change := &orderChange{service: s, order: order}
	if s.history == nil || s.resolveActor == nil {
		return change, nil
	}
	if orderLocation(order) <= 0 {
		logger.Ctx(ctx).Warn("Order has no location: its change is not written to the History",
			logger.Any("order_id", orderID))
		return change, nil
	}
	actor, err := s.resolveActor(ctx, businessID, orderLocation(order))
	if err != nil {
		return nil, &ActorRefusedError{Err: err}
	}
	change.actor = actor
	change.enabled = true
	currency, err := s.repo.OrderCurrency(ctx, businessID, orderID)
	if err != nil {
		logger.Ctx(ctx).Warn("Could not read an order's currency for the History",
			logger.Any("order_id", orderID), logger.Error(err))
	}
	change.currency = currency
	return change, nil
}

func orderLocation(order *domain.Order) int64 {
	if order.LocationID > 0 {
		return order.LocationID
	}
	return order.BranchID
}

// record writes the change's line. The change itself is already stored, so a
// failure here is logged rather than returned: answering with an error would
// invite a retry, and a retried refund would refund twice.
func (c *orderChange) record(ctx context.Context, line orderLine) {
	if c == nil || !c.enabled {
		return
	}
	order := c.order
	orderID := order.ID
	event := poshistory.Event{
		BusinessID:       businessOf(order),
		BranchID:         orderLocation(order),
		EmployeeID:       c.actor.EmployeeID,
		PosUserID:        c.actor.PosUserID,
		RecordedByUserID: c.actor.RecorderID,
		Action:           line.action,
		EntityType:       poshistory.EntityOrder,
		EntityID:         &orderID,
		Reason:           line.reason,
		Note:             line.note,
		Before:           withCurrency(line.before, c.currency),
		After:            withCurrency(line.after, c.currency),
		Key:              line.key,
	}
	if order.TerminalID > 0 {
		terminalID := order.TerminalID
		event.TerminalID = &terminalID
	}
	if order.SessionID > 0 {
		sessionID := order.SessionID
		event.SessionID = &sessionID
	}
	if err := c.service.history.Record(ctx, event); err != nil {
		logger.Ctx(ctx).Error("Failed to write an order change to the History",
			logger.Any("order_id", orderID),
			logger.Any("action", line.action),
			logger.Error(err))
	}
}

// withCurrency adds the order's currency to a state, so every line's amounts
// say what they are in whatever the state's shape.
func withCurrency(state any, currency string) any {
	if state == nil || currency == "" {
		return state
	}
	raw, err := json.Marshal(state)
	if err != nil {
		return state
	}
	fields := map[string]any{}
	if err := json.Unmarshal(raw, &fields); err != nil {
		return state
	}
	if _, set := fields["currency"]; !set {
		fields["currency"] = currency
	}
	return fields
}

func businessOf(order *domain.Order) int64 {
	if order.BusinessID > 0 {
		return order.BusinessID
	}
	return order.OwnerID
}

// orderLine is what one History line says about an order change.
type orderLine struct {
	action string
	key    string
	reason string
	note   string
	before any
	after  any
}

// orderState is an order as a History line shows it.
type orderState struct {
	OrderNumber    string  `json:"order_number,omitempty"`
	Status         string  `json:"status,omitempty"`
	Total          float64 `json:"total"`
	DiscountAmount float64 `json:"discount_amount,omitempty"`
	TableID        int64   `json:"table_id,omitempty"`
}

func stateOf(order *domain.Order) orderState {
	return orderState{
		OrderNumber:    order.OrderNumber,
		Status:         string(order.Status),
		Total:          order.Total,
		DiscountAmount: order.DiscountAmount,
		TableID:        order.TableID,
	}
}

// afterChange reads the order as the change left it, for the line's after
// state. A failed read leaves the line with what the change itself says.
func (c *orderChange) afterChange(ctx context.Context) *domain.Order {
	if c == nil || !c.enabled {
		return nil
	}
	order, err := c.service.repo.GetOrder(ctx, businessOf(c.order), c.order.ID)
	if err != nil {
		logger.Ctx(ctx).Warn("Could not read an order after its change for the History",
			logger.Any("order_id", c.order.ID), logger.Error(err))
		return nil
	}
	return order
}

// eventKey makes a line's key from the action, the order and what tells this
// change apart from another of the same kind on the same order.
func eventKey(action string, orderID int64, detail any) string {
	return fmt.Sprintf("%s:%d:%v", action, orderID, detail)
}

// occurrence tells apart changes that can happen more than once to the same
// order, such as two discounts. A clock reading is not enough: two discounts
// in the same microsecond would share a key and the second line would be lost.
func occurrence() string {
	return uuid.NewString()
}

// stateAfter is the order as the change left it, or as it was when it cannot
// be read again.
func stateAfter(ctx context.Context, c *orderChange) orderState {
	if order := c.afterChange(ctx); order != nil {
		return stateOf(order)
	}
	return stateOf(c.order)
}

// splitState keeps the order's own fields at the top, as every order line
// does, beside the orders it was split into.
type splitState struct {
	orderState
	IntoOrderIDs []int64 `json:"into_order_ids"`
}

// discountType is the kind of a discount as the History names it: the server
// also takes "percent" and "pct" for a percentage, and the POS sends "percent".
func discountType(kind string) string {
	switch strings.ToLower(strings.TrimSpace(kind)) {
	case "percent", "pct", "percentage":
		return "percentage"
	}
	return kind
}

type discountState struct {
	orderState
	DiscountType  string  `json:"discount_type,omitempty"`
	DiscountValue float64 `json:"discount_value"`
}

// itemState is one item of an order as a History line shows it.
type itemState struct {
	ItemID   int64   `json:"item_id"`
	Name     string  `json:"name"`
	Quantity float64 `json:"quantity"`
	Total    float64 `json:"total"`
	Status   string  `json:"status,omitempty"`
	// AfterKitchen is set when the item had already gone to the kitchen.
	AfterKitchen bool `json:"after_kitchen,omitempty"`
}

// itemVoidState is the order around an item taken off it: the order's own
// fields stay at the top, as on every order line, and the item has its key.
type itemVoidState struct {
	orderState
	Item itemState `json:"item"`
}

// itemVoidedLine is the line for an item taken off an order, keyed by the
// item so a repeated void writes it once.
func itemVoidedLine(ctx context.Context, c *orderChange, itemID int64) orderLine {
	item := itemState{ItemID: itemID}
	for _, candidate := range c.order.Items {
		if candidate.ID == itemID {
			item.Name = candidate.Name
			item.Quantity = candidate.Quantity
			item.Total = candidate.Total
			item.Status = string(candidate.Status)
			item.AfterKitchen = wentToKitchen(c.order.Status, candidate.Status)
		}
	}
	voided := item
	voided.Status = string(domain.ItemStatusCancelled)
	return orderLine{
		action: poshistory.ActionOrderItemVoided,
		key:    eventKey(poshistory.ActionOrderItemVoided, c.order.ID, itemID),
		before: itemVoidState{orderState: stateOf(c.order), Item: item},
		after:  itemVoidState{orderState: stateAfter(ctx, c), Item: voided},
	}
}

// wentToKitchen reports whether an item had reached the kitchen: it is being
// made or is done, or its order was sent.
func wentToKitchen(order domain.OrderStatus, item domain.ItemStatus) bool {
	switch item {
	case domain.ItemStatusPreparing, domain.ItemStatusReady, domain.ItemStatusServed:
		return true
	}
	switch order {
	case domain.OrderStatusPreparing, domain.OrderStatusReady, domain.OrderStatusServed:
		return true
	}
	return false
}

type refundState struct {
	orderState
	RefundID int64   `json:"refund_id"`
	Amount   float64 `json:"amount"`
	Approval string  `json:"approval,omitempty"`
}

// tableState is the order at a table, with the table's name as it was when
// the order moved, so the line still reads right after a table is renamed.
type tableState struct {
	orderState
	TableName string `json:"table_name,omitempty"`
}

func (s *Service) tableState(ctx context.Context, businessID int64, order *domain.Order, tableID int64) tableState {
	state := tableState{orderState: stateOf(order)}
	state.TableID = tableID
	if s.history == nil {
		return state
	}
	name, err := s.repo.TableName(ctx, businessID, tableID)
	if err != nil {
		logger.Ctx(ctx).Warn("Could not read a table's name for the History",
			logger.Any("table_id", tableID), logger.Error(err))
		return state
	}
	state.TableName = name
	return state
}

// itemCount is how many of an item an order holds.
type itemCount struct {
	Name     string  `json:"name"`
	Quantity float64 `json:"quantity"`
}

type changedState struct {
	orderState
	Items   []itemCount `json:"items,omitempty"`
	Removed []itemCount `json:"removed_items,omitempty"`
	Added   []itemCount `json:"added_items,omitempty"`
}

// itemLine is what makes two items on an order the same: the product, its
// name, its unit price (which its modifiers change) and its note. Two
// products that share a name are still different items.
type itemLine struct {
	menuItemID int64
	name       string
	unitPrice  float64
	notes      string
}

func lineOf(item domain.OrderItem) itemLine {
	return itemLine{item.MenuItemID, item.Name, item.UnitPrice, item.Notes}
}

// countItems adds up an order's live items by item line, in the order they
// first appear. Cancelled items no longer count.
func countItems(items []domain.OrderItem) ([]itemLine, map[itemLine]float64) {
	var order []itemLine
	counts := map[itemLine]float64{}
	for _, item := range items {
		if item.Status == domain.ItemStatusCancelled {
			continue
		}
		line := lineOf(item)
		if _, seen := counts[line]; !seen {
			order = append(order, line)
		}
		counts[line] += item.Quantity
	}
	return order, counts
}

func namedCounts(order []itemLine, counts map[itemLine]float64) []itemCount {
	named := make([]itemCount, 0, len(order))
	for _, line := range order {
		named = append(named, itemCount{Name: line.name, Quantity: counts[line]})
	}
	return named
}

// itemChanges is what an order lost and gained between two saves, item line
// by item line.
func itemChanges(before, after []domain.OrderItem) (removed, added []itemCount) {
	beforeOrder, had := countItems(before)
	afterOrder, has := countItems(after)
	for _, line := range beforeOrder {
		if gone := had[line] - has[line]; gone > 0 {
			removed = append(removed, itemCount{Name: line.name, Quantity: gone})
		}
	}
	for _, line := range afterOrder {
		if extra := has[line] - had[line]; extra > 0 {
			added = append(added, itemCount{Name: line.name, Quantity: extra})
		}
	}
	return removed, added
}

// orderChangedLine is the line for an unpaid order saved again with other
// items. It records what was removed and added; a save that changed no item
// writes nothing, since the till saves an order again before taking payment.
// Changes to the order's type, customer or notes are not History events.
func (s *Service) orderChangedLine(ctx context.Context, c *orderChange) (orderLine, bool) {
	if !c.enabled {
		return orderLine{}, false
	}
	now := c.afterChange(ctx)
	if now == nil {
		return orderLine{}, false
	}
	removed, added := itemChanges(c.order.Items, now.Items)
	if len(removed) == 0 && len(added) == 0 {
		return orderLine{}, false
	}
	return orderLine{
		action: poshistory.ActionOrderChanged,
		key:    eventKey(poshistory.ActionOrderChanged, c.order.ID, occurrence()),
		before: changedState{orderState: stateOf(c.order), Items: namedCounts(countItems(c.order.Items))},
		after: changedState{
			orderState: stateOf(now),
			Items:      namedCounts(countItems(now.Items)),
			Removed:    removed,
			Added:      added,
		},
	}, true
}

// ActorRefusedError is a change refused before anything was written because
// the PIN sign-in it carried was expired, forged or for another place. Err is
// the refusal to answer with.
type ActorRefusedError struct{ Err error }

func (e *ActorRefusedError) Error() string { return e.Err.Error() }
func (e *ActorRefusedError) Unwrap() error { return e.Err }
