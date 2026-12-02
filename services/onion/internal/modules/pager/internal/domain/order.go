package domain

import (
	"errors"
	"slices"
	"strings"
	"time"
)

// How a ticket opened.
const (
	SourceCustomer = "customer"
	SourceMenu     = "menu"
	SourceCounter  = "counter"
)

// The steps of an order as its customer sees them.
const (
	StagePending   = "pending"
	StageConfirmed = "confirmed"
	StagePreparing = "preparing"
	StageReady     = "ready"
	StageCollected = "collected"
	StageCancelled = "cancelled"
)

// Push kinds for the order steps; ready reuses PushReady.
const (
	PushConfirmed = "confirmed"
	PushPreparing = "preparing"
	PushCancelled = "cancelled"
	PushEta       = "eta"
)

// The menu checkout's fulfillment modes a venue can page.
const (
	FulfillmentSelfService = "self_service"
	FulfillmentPickup      = "pickup"
	FulfillmentDineIn      = "dine_in"
)

var (
	MenuOrderTypes        = []string{FulfillmentSelfService, FulfillmentPickup, FulfillmentDineIn}
	DefaultMenuOrderTypes = []string{FulfillmentSelfService, FulfillmentPickup}
)

// OrderLifetime is how long a ticket that follows an order stays open: a menu
// order can wait to be accepted, and its customer to come for it, far longer
// than a walk-in phone.
const OrderLifetime = 6 * time.Hour

func OrderSince(now time.Time) time.Time {
	return now.Add(-OrderLifetime)
}

// MaxOrdersPer15Min bounds the kitchen capacity a venue can set.
const MaxOrdersPer15Min = 50

// BusyExtraOptions and BusyForOptions are what Busy Mode offers, as on Square.
var (
	BusyExtraOptions = []int{10, 15, 20}
	BusyForOptions   = []int{15, 30, 60}
)

const maxCancelReasonLength = 120

var (
	ErrNotAnOrder          = errors.New("pager ticket does not follow an order")
	ErrCounterOrdersOff    = errors.New("pager venue does not page counter orders")
	ErrInvalidOrderStatus  = errors.New("pager order status is invalid")
	ErrInvalidOrderTypes   = errors.New("pager menu order types are invalid")
	ErrInvalidCapacity     = errors.New("pager kitchen capacity is invalid")
	ErrInvalidBusyMode     = errors.New("pager busy mode is invalid")
	ErrOrderNotFound       = errors.New("pager order not found")
	ErrOrderStatusRejected = errors.New("pager order status change was refused")
)

// Order is what the pager reads of a POS order.
type Order struct {
	ID            int64
	LocationID    int64
	Number        string
	Status        string
	PaymentStatus string
	// ItemStatuses are the kitchen states of the order's lines.
	ItemStatuses []string
	// MenuItemIDs are the products ordered, for their prep times.
	MenuItemIDs []int64
}

// OrderStage is the step the customer sees for a POS order, or "" for a state
// that says nothing new (held, or paid with nothing started). A paid order
// keeps "paid" as its status, so its kitchen lines say how far it has come.
func OrderStage(order Order) string {
	switch order.Status {
	case "cancelled", "voided", "refunded":
		return StageCancelled
	case "served":
		return StageCollected
	case "held":
		return ""
	case "pending":
		return StagePending
	case "confirmed":
		return StageConfirmed
	case "preparing":
		return StagePreparing
	case "ready":
		return StageReady
	case "paid":
		return stageFromItems(order.ItemStatuses)
	}
	return ""
}

func stageFromItems(statuses []string) string {
	live, ready, served, started := 0, 0, 0, 0
	for _, status := range statuses {
		switch status {
		case "cancelled":
			continue
		case "served":
			served++
			ready++
		case "ready":
			ready++
		case "preparing":
			started++
		}
		live++
	}
	switch {
	case live > 0 && served == live:
		return StageCollected
	case live > 0 && ready == live:
		return StageReady
	case ready > 0 || started > 0:
		return StagePreparing
	}
	// Paying says nothing about whether the venue took the order on.
	return ""
}

// TicketStatusFor is the ticket status an order stage puts a ticket in.
func TicketStatusFor(stage string) string {
	switch stage {
	case StageReady:
		return StatusReady
	case StageCollected:
		return StatusCollected
	case StageCancelled:
		return StatusCancelled
	}
	return StatusWaiting
}

// PushKindFor is the push an order stage sends, "" for none.
func PushKindFor(stage string) string {
	switch stage {
	case StageConfirmed:
		return PushConfirmed
	case StagePreparing:
		return PushPreparing
	case StageReady:
		return PushReady
	case StageCancelled:
		return PushCancelled
	}
	return ""
}

// POSStatusFor is the POS order status a board action asks for. Staff can
// accept, start, finish, hand over or cancel an order.
func POSStatusFor(action string) (string, error) {
	switch action {
	case "confirmed", "preparing", "ready", "served", "cancelled":
		return action, nil
	}
	return "", ErrInvalidOrderStatus
}

// NormalizeCancelReason trims and bounds what the customer is told.
func NormalizeCancelReason(raw string) string {
	reason := strings.TrimSpace(raw)
	if len([]rune(reason)) > maxCancelReasonLength {
		reason = string([]rune(reason)[:maxCancelReasonLength])
	}
	return reason
}

// ParseMenuOrderTypes reads a comma separated list of fulfillment modes; empty
// is none.
func ParseMenuOrderTypes(raw string) ([]string, error) {
	out := []string{}
	for _, part := range strings.Split(raw, ",") {
		mode := strings.TrimSpace(part)
		if mode == "" {
			continue
		}
		if !slices.Contains(MenuOrderTypes, mode) {
			return nil, ErrInvalidOrderTypes
		}
		if !slices.Contains(out, mode) {
			out = append(out, mode)
		}
	}
	return out, nil
}

// Estimate inputs for one order.
type EstimateInput struct {
	// ItemMinutes are the order's items' prep times; empty when none are set.
	ItemMinutes []int
	// FallbackMinutes is the venue's usual time, used when no item has one.
	FallbackMinutes int
	// OrdersPer15Min is the kitchen capacity; 0 ignores load.
	OrdersPer15Min int
	// SlotLoad counts the open orders already expected in each 15-minute slot
	// from now, slot 0 first.
	SlotLoad  []int
	BusyExtra int
}

// EstimateMinutes follows the industry pattern: the longest item (they cook in
// parallel), else the venue default; pushed to the first 15-minute slot with
// room when the venue sets a capacity; plus Busy Mode. 0 means no estimate.
// The result is capped at MaxPrepMinutes.
func EstimateMinutes(in EstimateInput) int {
	base := 0
	for _, minutes := range in.ItemMinutes {
		base = max(base, minutes)
	}
	if base == 0 {
		base = in.FallbackMinutes
	}
	if base <= 0 {
		return 0
	}
	if in.OrdersPer15Min > 0 {
		slot := base / 15
		for slot < len(in.SlotLoad) && in.SlotLoad[slot] >= in.OrdersPer15Min {
			slot++
		}
		base = max(base, slot*15)
	}
	return min(base+in.BusyExtra, MaxPrepMinutes)
}
