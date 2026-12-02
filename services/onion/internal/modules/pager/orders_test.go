package pager

import (
	"context"
	"fmt"
	"net/http"
	"sync"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/pager/internal/application"
	"github.com/voxire/onion/internal/modules/pager/internal/domain"
)

// fakePOS stands in for the POS: orders by id, and a status change that tells
// the pager straight away, as the real POS observer does.
type fakePOS struct {
	mu      sync.Mutex
	orders  map[int64]domain.Order
	owner   map[int64]int64
	prep    map[int64]int
	refuse  bool
	service *application.Service
}

func (p *fakePOS) Order(_ context.Context, businessID, orderID int64) (domain.Order, error) {
	p.mu.Lock()
	defer p.mu.Unlock()
	order, ok := p.orders[orderID]
	if !ok || p.owner[orderID] != businessID {
		return domain.Order{}, domain.ErrOrderNotFound
	}
	return order, nil
}

func (p *fakePOS) SetOrderStatus(ctx context.Context, businessID, orderID int64, status string) error {
	p.mu.Lock()
	if p.refuse {
		p.mu.Unlock()
		return domain.ErrOrderStatusRejected
	}
	order := p.orders[orderID]
	order.Status = status
	p.orders[orderID] = order
	p.mu.Unlock()
	p.service.OrderChanged(ctx, businessID, orderID)
	return nil
}

func (p *fakePOS) PrepMinutes(_ context.Context, _, _ int64, ids []int64) (map[int64]int, error) {
	out := map[int64]int{}
	for _, id := range ids {
		if minutes, ok := p.prep[id]; ok {
			out[id] = minutes
		}
	}
	return out, nil
}

// move is the POS (or the kitchen) moving an order, which tells the pager.
func (p *fakePOS) move(h *harness, v venue, orderID int64, status string, items ...string) {
	p.mu.Lock()
	order := p.orders[orderID]
	order.Status = status
	if items != nil {
		order.ItemStatuses = items
	}
	p.orders[orderID] = order
	p.mu.Unlock()
	p.service.OrderChanged(context.Background(), v.businessID, orderID)
}

func (h *harness) withPOS() *fakePOS {
	pos := &fakePOS{orders: map[int64]domain.Order{}, owner: map[int64]int64{}, prep: map[int64]int{}, service: h.service}
	h.service.UseOrders(pos)
	return pos
}

func (p *fakePOS) add(v venue, orderID int64, number string, items ...int64) {
	p.mu.Lock()
	defer p.mu.Unlock()
	p.orders[orderID] = domain.Order{ID: orderID, Number: number, Status: "pending", MenuItemIDs: items}
	p.owner[orderID] = v.businessID
}

func (h *harness) menuTicket(v venue, orderID int64, fulfillment string) string {
	h.Helper()
	token, err := h.service.OpenMenuOrderTicket(context.Background(), v.businessID, orderID, fulfillment)
	if err != nil {
		h.Fatalf("open menu order ticket: %v", err)
	}
	return token
}

func (h *harness) boardTicket(v venue, label string) map[string]any {
	h.Helper()
	for _, ticket := range h.open(v) {
		if ticket["label"] == label {
			return ticket
		}
	}
	return nil
}

func TestMenuCheckoutOpensATicketOnlyForPagedOrders(t *testing.T) {
	eachBackend(t, func(h *harness) {
		pos := h.withPOS()
		pos.add(h.a, 501, "ORD-20261202-0042")
		pos.add(h.a, 502, "ORD-20261202-0043")
		pos.add(h.a, 503, "ORD-20261202-0044")

		if token := h.menuTicket(h.a, 501, domain.FulfillmentSelfService); token != "" {
			h.Fatalf("a venue with the pager off got ticket %q", token)
		}
		h.enable(h.a)
		if token := h.menuTicket(h.a, 501, domain.FulfillmentDineIn); token != "" {
			h.Fatalf("dine-in is off by default but got ticket %q", token)
		}

		token := h.menuTicket(h.a, 501, domain.FulfillmentSelfService)
		if token == "" {
			h.Fatalf("a self-service order got no ticket")
		}
		if again := h.menuTicket(h.a, 501, domain.FulfillmentSelfService); again != token {
			h.Fatalf("opening again gave %q, want the same ticket %q", again, token)
		}
		page := h.want(h.publicTicket(token), http.StatusOK, "")
		if page.text("label") != "42" || page.text("status") != domain.StatusWaiting ||
			page.text("order_status") != domain.StagePending || page.text("source") != domain.SourceMenu {
			h.Fatalf("menu ticket = %v", page.body)
		}
		if ticket := h.boardTicket(h.a, "42"); ticket == nil || ticket["order_id"] != "501" {
			h.Fatalf("board ticket = %v, want order 501", ticket)
		}

		h.want(h.call(h.a.owner, http.MethodPut, "/pager/v1/settings", `{"menu_order_types":"pickup,dine_in"}`), http.StatusOK, "")
		if token := h.menuTicket(h.a, 502, domain.FulfillmentSelfService); token != "" {
			h.Fatalf("self-service was switched off but got ticket %q", token)
		}
		if token := h.menuTicket(h.a, 502, domain.FulfillmentDineIn); token == "" {
			h.Fatalf("dine-in was switched on but got no ticket")
		}
		h.want(h.call(h.a.owner, http.MethodPut, "/pager/v1/settings", `{"menu_orders":false}`), http.StatusOK, "")
		if token := h.menuTicket(h.a, 503, domain.FulfillmentPickup); token != "" {
			h.Fatalf("menu orders were switched off but got ticket %q", token)
		}
		h.want(h.call(h.a.owner, http.MethodPut, "/pager/v1/settings", `{"menu_order_types":"takeaway"}`), http.StatusBadRequest, "invalid_menu_order_types")
	})
}

func TestEveryPOSStepRingsTheMenuCustomer(t *testing.T) {
	eachBackend(t, func(h *harness) {
		push := h.enablePush()
		pos := h.withPOS()
		h.enable(h.a)
		pos.add(h.a, 601, "ORD-20261202-0007")
		token := h.menuTicket(h.a, 601, domain.FulfillmentSelfService)
		h.want(h.subscribe(token, endpoint("a"), testP256dh, testAuth), http.StatusOK, "")

		step := func(status string, want map[string]string, kind string) map[string]any {
			h.Helper()
			h.clock.advance(time.Minute)
			pos.move(h, h.a, 601, status)
			page := h.want(h.publicTicket(token), http.StatusOK, "").body
			for key, value := range want {
				if fmt.Sprint(page[key]) != value {
					h.Fatalf("after %s: %s = %v, want %s (%v)", status, key, page[key], value, page)
				}
			}
			sent := push.take()
			if kind == "" && len(sent) != 0 || kind != "" && (len(sent) != 1 || sent[0].payload["kind"] != kind) {
				h.Fatalf("after %s pushed %v, want %q", status, sent, kind)
			}
			return page
		}

		accepted := step("confirmed", map[string]string{"status": "waiting", "order_status": "confirmed"}, domain.PushConfirmed)
		if accepted["alert_at"] == nil {
			h.Fatalf("accepting rang nothing: %v", accepted)
		}
		// The customer silences the accepted alarm; the next step rings again.
		h.want(h.call(nil, http.MethodPost, "/pager/v1/public/tickets/"+token+"/acknowledge", ""), http.StatusOK, "")
		if page := h.publicTicket(token); page.text("acknowledged_at") == "" {
			h.Fatalf("an order step could not be silenced: %v", page.body)
		}
		preparing := step("preparing", map[string]string{"order_status": "preparing"}, domain.PushPreparing)
		if preparing["acknowledged_at"] != nil {
			h.Fatalf("a new step kept the old silence: %v", preparing)
		}
		// Held says nothing new to the customer.
		step("held", map[string]string{"order_status": "preparing"}, "")
		step("ready", map[string]string{"status": "ready", "order_status": "ready"}, domain.PushReady)
		step("served", map[string]string{"status": "collected", "order_status": "collected"}, "")
		if rows := h.pushRows(h.a); rows != 0 {
			h.Fatalf("%d subscriptions left once the order was handed over", rows)
		}
		// A late change after the order is over changes nothing.
		step("cancelled", map[string]string{"status": "collected"}, "")
	})
}

func TestAPaidOrderFollowsItsKitchenLines(t *testing.T) {
	cases := []struct {
		items []string
		want  string
	}{
		{[]string{"pending", "pending"}, ""},
		{[]string{"preparing", "pending"}, domain.StagePreparing},
		{[]string{"ready", "pending"}, domain.StagePreparing},
		{[]string{"ready", "cancelled", "ready"}, domain.StageReady},
		{[]string{"served", "ready"}, domain.StageReady},
		{[]string{"served", "served"}, domain.StageCollected},
	}
	for _, c := range cases {
		got := domain.OrderStage(domain.Order{Status: "paid", ItemStatuses: c.items})
		if got != c.want {
			t.Errorf("paid with %v = %q, want %q", c.items, got, c.want)
		}
	}
	for status, want := range map[string]string{"voided": domain.StageCancelled, "refunded": domain.StageCancelled, "held": ""} {
		if got := domain.OrderStage(domain.Order{Status: status}); got != want {
			t.Errorf("%s = %q, want %q", status, got, want)
		}
	}
}

func TestTheBoardMovesTheOrderThroughThePOS(t *testing.T) {
	eachBackend(t, func(h *harness) {
		pos := h.withPOS()
		h.enable(h.a)
		pos.add(h.a, 701, "ORD-20261202-0011")
		token := h.menuTicket(h.a, 701, domain.FulfillmentPickup)
		id := h.boardTicket(h.a, "11")["id"]

		list := h.want(h.call(h.a.member, http.MethodGet, "/pager/v1/tickets", ""), http.StatusOK, "")
		if list.body["can_manage_orders"] == true {
			h.Fatalf("a member without the order permission may manage orders")
		}
		// A member without the order permission sees the order but cannot move it.
		h.want(h.call(h.a.member, http.MethodPost, fmt.Sprintf("/pager/v1/tickets/%v/order-status", id), `{"status":"confirmed"}`), http.StatusForbidden, "forbidden")
		h.want(h.move(h.a.member, id, "ready"), http.StatusForbidden, "forbidden")
		h.want(h.move(h.a.member, id, "remind"), http.StatusForbidden, "forbidden")
		h.want(h.call(h.a.member, http.MethodPost, fmt.Sprintf("/pager/v1/tickets/%v/eta", id), `{"minutes":25}`), http.StatusForbidden, "forbidden")

		h.want(h.call(h.a.owner, http.MethodPost, fmt.Sprintf("/pager/v1/tickets/%v/order-status", id), `{"status":"confirmed"}`), http.StatusOK, "")
		if status := pos.orders[701].Status; status != "confirmed" {
			h.Fatalf("POS order = %q, want confirmed", status)
		}
		// The board's own Ready and Collected move the order too.
		h.want(h.move(h.a.owner, id, "ready"), http.StatusOK, "")
		if status := pos.orders[701].Status; status != "ready" {
			h.Fatalf("POS order after Ready = %q", status)
		}
		h.want(h.move(h.a.owner, id, "collect"), http.StatusOK, "")
		if status := pos.orders[701].Status; status != "served" {
			h.Fatalf("POS order after Collected = %q", status)
		}
		if page := h.publicTicket(token); page.text("status") != domain.StatusCollected {
			h.Fatalf("ticket after Collected = %v", page.body)
		}

		pos.add(h.a, 702, "ORD-20261202-0012")
		cancelled := h.menuTicket(h.a, 702, domain.FulfillmentPickup)
		id = h.boardTicket(h.a, "12")["id"]
		h.want(h.call(h.a.owner, http.MethodPost, fmt.Sprintf("/pager/v1/tickets/%v/order-status", id), `{"status":"cancelled","reason":"Out of oat milk"}`), http.StatusOK, "")
		page := h.publicTicket(cancelled)
		if page.text("status") != domain.StatusCancelled || page.text("cancel_reason") != "Out of oat milk" {
			h.Fatalf("cancelled ticket = %v", page.body)
		}

		pos.add(h.a, 703, "ORD-20261202-0013")
		h.menuTicket(h.a, 703, domain.FulfillmentPickup)
		id = h.boardTicket(h.a, "13")["id"]
		h.want(h.call(h.a.owner, http.MethodPost, fmt.Sprintf("/pager/v1/tickets/%v/order-status", id), `{"status":"paid"}`), http.StatusBadRequest, "invalid_order_status")
		pos.refuse = true
		h.want(h.call(h.a.owner, http.MethodPost, fmt.Sprintf("/pager/v1/tickets/%v/order-status", id), `{"status":"ready"}`), http.StatusConflict, "order_status_refused")

		// A walk-in ticket has no order to move.
		_, walkIn := h.labelled(h.a, "90")
		h.want(h.call(h.a.owner, http.MethodPost, fmt.Sprintf("/pager/v1/tickets/%v/order-status", walkIn), `{"status":"ready"}`), http.StatusConflict, "not_an_order")
	})
}

func TestCounterOrdersOpenAConfirmedTicket(t *testing.T) {
	eachBackend(t, func(h *harness) {
		pos := h.withPOS()
		h.enable(h.a)
		pos.add(h.a, 801, "ORD-20261202-0101")
		pos.add(h.b, 802, "ORD-20261202-0102")

		r := h.want(h.call(h.a.owner, http.MethodPost, "/pager/v1/orders/801/ticket", ""), http.StatusOK, "")
		if r.text("public_token") == "" || r.ticket()["order_status"] != domain.StageConfirmed || r.ticket()["source"] != domain.SourceCounter {
			h.Fatalf("counter ticket = %v", r.body)
		}
		again := h.want(h.call(h.a.owner, http.MethodPost, "/pager/v1/orders/801/ticket", ""), http.StatusOK, "")
		if again.text("public_token") != r.text("public_token") {
			h.Fatalf("a second QR gave another ticket")
		}
		// Another business's order is not found, and members need the order permission.
		h.want(h.call(h.a.owner, http.MethodPost, "/pager/v1/orders/802/ticket", ""), http.StatusNotFound, "order_not_found")
		h.want(h.call(h.a.member, http.MethodPost, "/pager/v1/orders/801/ticket", ""), http.StatusForbidden, "forbidden")

		h.want(h.call(h.a.owner, http.MethodPut, "/pager/v1/settings", `{"counter_orders":false}`), http.StatusOK, "")
		pos.add(h.a, 803, "ORD-20261202-0103")
		h.want(h.call(h.a.owner, http.MethodPost, "/pager/v1/orders/803/ticket", ""), http.StatusConflict, "counter_orders_off")
	})
}

func TestOrderTicketsOutliveWalkInTickets(t *testing.T) {
	eachBackend(t, func(h *harness) {
		pos := h.withPOS()
		h.enable(h.a)
		pos.add(h.a, 901, "ORD-20261202-0201")
		token := h.menuTicket(h.a, 901, domain.FulfillmentSelfService)
		_, _ = h.labelled(h.a, "77")

		h.clock.advance(2 * time.Hour)
		h.sweep()
		if page := h.publicTicket(token); page.text("status") != domain.StatusWaiting {
			h.Fatalf("an order ticket expired after 2 hours: %v", page.body)
		}
		if h.boardTicket(h.a, "77") != nil {
			h.Fatalf("a walk-in ticket outlived its hour")
		}
		h.clock.advance(domain.OrderLifetime)
		h.sweep()
		if page := h.publicTicket(token); page.text("status") != domain.StatusExpired {
			h.Fatalf("an order ticket outlived %v: %v", domain.OrderLifetime, page.body)
		}
	})
}

func TestTheSweepCatchesUpAMissedPOSChange(t *testing.T) {
	eachBackend(t, func(h *harness) {
		pos := h.withPOS()
		h.enable(h.a)
		pos.add(h.a, 951, "ORD-20261202-0301")
		token := h.menuTicket(h.a, 951, domain.FulfillmentSelfService)
		// The POS changed without telling the pager.
		pos.mu.Lock()
		order := pos.orders[951]
		order.Status = "ready"
		pos.orders[951] = order
		pos.mu.Unlock()
		h.sweep()
		if page := h.publicTicket(token); page.text("status") != domain.StatusReady {
			h.Fatalf("the sweep left a ready order waiting: %v", page.body)
		}
	})
}

func TestEstimatesFollowItemsCapacityAndBusyMode(t *testing.T) {
	eachBackend(t, func(h *harness) {
		pos := h.withPOS()
		h.enable(h.a)
		pos.prep[1], pos.prep[2] = 4, 9
		pos.add(h.a, 1001, "ORD-1", 1, 2, 3)
		token := h.menuTicket(h.a, 1001, domain.FulfillmentSelfService)
		page := h.publicTicket(token)
		if page.text("expected_ready_at") != "2026-11-19T12:09:00.000Z" {
			h.Fatalf("estimate = %q, want the longest item, 9 minutes", page.text("expected_ready_at"))
		}

		h.want(h.call(h.a.owner, http.MethodPut, "/pager/v1/settings", `{"busy_extra_minutes":15,"busy_for_minutes":30}`), http.StatusOK, "")
		pos.add(h.a, 1002, "ORD-2", 1)
		if eta := h.publicTicket(h.menuTicket(h.a, 1002, domain.FulfillmentSelfService)).text("expected_ready_at"); eta != "2026-11-19T12:19:00.000Z" {
			h.Fatalf("busy estimate = %q, want 4 + 15 minutes", eta)
		}
		h.want(h.call(h.a.owner, http.MethodPut, "/pager/v1/settings", `{"busy_extra_minutes":15}`), http.StatusBadRequest, "invalid_busy_mode")
		h.want(h.call(h.a.owner, http.MethodPut, "/pager/v1/settings", `{"busy_extra_minutes":0}`), http.StatusOK, "")
		// One order per 15 minutes: the slot that has one already pushes the next along.
		h.want(h.call(h.a.owner, http.MethodPut, "/pager/v1/settings", `{"orders_per_15min":1}`), http.StatusOK, "")
		pos.add(h.a, 1003, "ORD-3", 1)
		if eta := h.publicTicket(h.menuTicket(h.a, 1003, domain.FulfillmentSelfService)).text("expected_ready_at"); eta != "2026-11-19T12:30:00.000Z" {
			h.Fatalf("estimate in a full kitchen = %q, want the first free slot", eta)
		}

		// Staff who run orders can set a new estimate, which rings the phone.
		id := h.boardTicket(h.a, "1")["id"]
		r := h.want(h.call(h.a.owner, http.MethodPost, fmt.Sprintf("/pager/v1/tickets/%v/eta", id), `{"minutes":25}`), http.StatusOK, "")
		if r.ticket()["expected_ready_at"] != "2026-11-19T12:25:00.000Z" || r.ticket()["alert_at"] == nil {
			h.Fatalf("eta = %v", r.ticket())
		}

		// Busy Mode reads as off in the settings once it has run out.
		h.want(h.call(h.a.owner, http.MethodPut, "/pager/v1/settings", `{"busy_extra_minutes":10,"busy_for_minutes":15}`), http.StatusOK, "")
		h.clock.advance(16 * time.Minute)
		if got := h.want(h.call(h.a.owner, http.MethodGet, "/pager/v1/settings", ""), http.StatusOK, ""); got.body["busy_extra_minutes"] != nil && got.body["busy_extra_minutes"] != float64(0) {
			h.Fatalf("expired Busy Mode still reads %v", got.body["busy_extra_minutes"])
		}
	})
}

func TestStaffWhoRunOrdersSwitchBusyMode(t *testing.T) {
	eachBackend(t, func(h *harness) {
		h.enable(h.a)
		h.want(h.call(h.a.member, http.MethodPost, "/pager/v1/busy", `{"extra_minutes":15,"for_minutes":30}`), http.StatusForbidden, "forbidden")

		r := h.want(h.call(h.a.owner, http.MethodPost, "/pager/v1/busy", `{"extra_minutes":15,"for_minutes":30}`), http.StatusOK, "")
		if r.body["busy_extra_minutes"] != float64(15) || r.text("busy_until") != "2026-11-19T12:30:00.000Z" {
			h.Fatalf("busy mode = %v", r.body)
		}
		list := h.want(h.call(h.a.member, http.MethodGet, "/pager/v1/tickets", ""), http.StatusOK, "")
		if list.body["busy_extra_minutes"] != float64(15) {
			h.Fatalf("the board does not see Busy Mode: %v", list.body)
		}
		h.want(h.call(h.a.owner, http.MethodPost, "/pager/v1/busy", `{"extra_minutes":15}`), http.StatusBadRequest, "invalid_busy_mode")
		h.want(h.call(h.a.owner, http.MethodPost, "/pager/v1/busy", `{"extra_minutes":0}`), http.StatusOK, "")
		list = h.want(h.call(h.a.member, http.MethodGet, "/pager/v1/tickets", ""), http.StatusOK, "")
		if v := list.body["busy_extra_minutes"]; v != nil && v != float64(0) {
			h.Fatalf("Busy Mode still on after turning it off: %v", v)
		}
	})
}

func TestShortOrderNumbers(t *testing.T) {
	for number, want := range map[string]string{
		"ORD-20261202-0042": "42",
		"ORD-20261202-0000": "0",
		"A17":               "A17",
		"42":                "42",
		"Sara":              "Sara",
		"":                  "",
	} {
		if got := application.ShortOrderNumber(number); got != want {
			t.Errorf("ShortOrderNumber(%q) = %q, want %q", number, got, want)
		}
	}
}
