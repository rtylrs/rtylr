package application

import (
	"context"
	"encoding/json"
	"errors"
	"strings"
	"testing"

	"github.com/voxire/onion/internal/modules/pos/orders/internal/domain"
	"github.com/voxire/onion/internal/platform/poshistory"
)

// fakeHistory keeps the lines written, or fails every write.
type fakeHistory struct {
	events []poshistory.Event
	fail   bool
}

func (h *fakeHistory) Record(_ context.Context, event poshistory.Event) error {
	if h.fail {
		return errors.New("history down")
	}
	h.events = append(h.events, event)
	return nil
}

func (h *fakeHistory) After(context.Context, int64, string) (json.RawMessage, bool, error) {
	return nil, false, nil
}

// historyRepo is one order of business 7 at location 3, changed in memory.
type historyRepo struct {
	fakePublicOrderRepo
	order    domain.Order
	writes   int
	failure  error
	currency string
}

func newHistoryRepo() *historyRepo {
	return &historyRepo{order: domain.Order{
		ID: 70, OwnerID: 7, BusinessID: 7, LocationID: 3, TerminalID: 4, SessionID: 9, TableID: 11,
		OrderNumber: "A-12", Status: domain.OrderStatusPreparing, Total: 30,
		Items: []domain.OrderItem{
			{ID: 701, MenuItemID: 1, Name: "Latte", Quantity: 2, UnitPrice: 5, Total: 10, Status: domain.ItemStatusPending},
			{ID: 702, MenuItemID: 2, Name: "Cake", Quantity: 1, UnitPrice: 20, Total: 20, Status: domain.ItemStatusPending},
		},
	}}
}

func (r *historyRepo) GetOrder(_ context.Context, businessID, orderID int64) (*domain.Order, error) {
	if businessID != r.order.BusinessID || orderID != r.order.ID {
		return nil, domain.ErrOrderNotFound
	}
	copied := r.order
	return &copied, nil
}

func (r *historyRepo) write() error {
	if r.failure != nil {
		return r.failure
	}
	r.writes++
	return nil
}

func (r *historyRepo) VoidOrder(context.Context, int64, int64, string) error {
	if err := r.write(); err != nil {
		return err
	}
	r.order.Status = domain.OrderStatusVoided
	return nil
}

func (r *historyRepo) VoidOrderItem(context.Context, int64, int64, int64) error {
	if err := r.write(); err != nil {
		return err
	}
	r.order.Total = 20
	return nil
}

func (r *historyRepo) GetCurrentOpenSession(context.Context, int64, int64) (*domain.Session, error) {
	return nil, nil
}

func (r *historyRepo) GetOrderSessionID(context.Context, int64, int64) (int64, error) {
	return 0, nil
}

func (r *historyRepo) CreateRefund(context.Context, int64, int64, int64, int64, float64, string) (int64, error) {
	if err := r.write(); err != nil {
		return 0, err
	}
	return 55, nil
}

func (r *historyRepo) ApplyDiscount(context.Context, int64, int64, domain.DiscountInput) error {
	if err := r.write(); err != nil {
		return err
	}
	r.order.DiscountAmount = 3
	r.order.Total = 27
	return nil
}

func (r *historyRepo) SplitOrder(context.Context, int64, int64, [][]int64) ([]int64, error) {
	if err := r.write(); err != nil {
		return nil, err
	}
	return []int64{81, 82}, nil
}

func (r *historyRepo) TransferTable(_ context.Context, _, _, _, newTableID int64) error {
	if err := r.write(); err != nil {
		return err
	}
	r.order.TableID = newTableID
	return nil
}

func (r *historyRepo) OrderCurrency(_ context.Context, businessID, _ int64) (string, error) {
	if businessID != 7 {
		return "", domain.ErrOrderNotFound
	}
	return r.currency, nil
}

func (r *historyRepo) TableName(_ context.Context, businessID, tableID int64) (string, error) {
	if businessID != 7 {
		return "", nil
	}
	return map[int64]string{11: "Terrace 1", 12: "Window 2"}[tableID], nil
}

// ResumeOrder saves the order with the input's items. Like the real
// repository, it leaves the order's table as it was.
func (r *historyRepo) ResumeOrder(_ context.Context, _, _, _ int64, input domain.OrderInput) error {
	if err := r.write(); err != nil {
		return err
	}
	items := make([]domain.OrderItem, 0, len(input.Items))
	for i, item := range input.Items {
		items = append(items, domain.OrderItem{ID: int64(800 + i), MenuItemID: item.MenuItemID, Name: item.Name, Quantity: item.Quantity, UnitPrice: item.UnitPrice, Notes: item.Notes, Status: domain.ItemStatusPending})
	}
	r.order.Items = items
	return nil
}

var pinEmployee = Actor{EmployeeID: 42, RecorderID: 5, PosUserID: int64Ptr(420)}

func int64Ptr(v int64) *int64 { return &v }

// historyService wires the History with a resolver that names the PIN
// employee at the order's own location and refuses anywhere else.
func historyService(repo *historyRepo, history *fakeHistory) (*Service, *[]int64) {
	var asked []int64
	svc := NewService(repo, nil).WithOrderHistory(history, func(_ context.Context, businessID, locationID int64) (Actor, error) {
		asked = append(asked, locationID)
		if businessID != 7 || locationID != 3 {
			return Actor{}, errors.New("PIN sign-in is for another location")
		}
		return pinEmployee, nil
	})
	return svc, &asked
}

func after(t *testing.T, event poshistory.Event) map[string]any {
	t.Helper()
	raw, err := poshistory.State(event.After)
	if err != nil {
		t.Fatal(err)
	}
	var state map[string]any
	if err := json.Unmarshal(raw, &state); err != nil {
		t.Fatal(err)
	}
	return state
}

func onlyLine(t *testing.T, history *fakeHistory) poshistory.Event {
	t.Helper()
	if len(history.events) != 1 {
		t.Fatalf("lines = %d, want 1: %+v", len(history.events), history.events)
	}
	return history.events[0]
}

func TestVoidWritesALineNamingThePINEmployee(t *testing.T) {
	repo, history := newHistoryRepo(), &fakeHistory{}
	svc, asked := historyService(repo, history)

	if err := svc.VoidOrder(context.Background(), 7, 70, "customer_left", "table 4 walked out"); err != nil {
		t.Fatal(err)
	}
	line := onlyLine(t, history)
	if line.Action != poshistory.ActionOrderVoided || line.Reason != "customer_left" || line.Note != "table 4 walked out" {
		t.Fatalf("line = %+v", line)
	}
	if line.BusinessID != 7 || line.BranchID != 3 || *line.TerminalID != 4 || *line.SessionID != 9 || *line.EntityID != 70 {
		t.Fatalf("line places = %+v", line)
	}
	if line.EmployeeID != 42 || line.RecordedByUserID != 5 || *line.PosUserID != 420 {
		t.Fatalf("line people = %+v", line)
	}
	if got := after(t, line); got["status"] != "voided" || got["order_number"] != "A-12" {
		t.Fatalf("after = %v", got)
	}
	if len(*asked) != 1 || (*asked)[0] != 3 {
		t.Fatalf("actor asked for locations %v, want [3]", *asked)
	}
	if err := line.Validate(); err != nil {
		t.Fatalf("line is not a valid History event: %v", err)
	}
}

func TestARefusedPINChangesNothing(t *testing.T) {
	repo, history := newHistoryRepo(), &fakeHistory{}
	repo.order.LocationID = 8
	svc, _ := historyService(repo, history)

	if err := svc.VoidOrder(context.Background(), 7, 70, "x", ""); err == nil {
		t.Fatal("void with a PIN sign-in for another location succeeded")
	}
	if repo.writes != 0 || len(history.events) != 0 {
		t.Fatalf("writes = %d, lines = %d; want nothing", repo.writes, len(history.events))
	}
}

func TestAnotherBusinessOrderIsNotFoundAndWritesNothing(t *testing.T) {
	repo, history := newHistoryRepo(), &fakeHistory{}
	svc, asked := historyService(repo, history)

	if err := svc.VoidOrder(context.Background(), 8, 70, "x", ""); !errors.Is(err, domain.ErrOrderNotFound) {
		t.Fatalf("err = %v, want not found", err)
	}
	if repo.writes != 0 || len(history.events) != 0 || len(*asked) != 0 {
		t.Fatalf("writes = %d, lines = %d, asked = %v; want nothing", repo.writes, len(history.events), *asked)
	}
}

func TestAFailedChangeWritesNoLine(t *testing.T) {
	repo, history := newHistoryRepo(), &fakeHistory{}
	repo.failure = errors.New("db down")
	svc, _ := historyService(repo, history)

	if err := svc.VoidOrder(context.Background(), 7, 70, "x", ""); err == nil {
		t.Fatal("void succeeded")
	}
	if len(history.events) != 0 {
		t.Fatalf("lines = %d, want 0", len(history.events))
	}
}

func TestAFailedHistoryWriteStillAnswersTheRefund(t *testing.T) {
	repo, history := newHistoryRepo(), &fakeHistory{fail: true}
	svc, _ := historyService(repo, history)

	id, err := svc.ProcessRefund(context.Background(), 7, 5, domain.RefundInput{OrderID: 70, Amount: 4, Reason: "cold"})
	if err != nil || id != 55 {
		t.Fatalf("refund = %d, %v; want 55 and no error", id, err)
	}
}

func TestRefundLineCarriesTheRefund(t *testing.T) {
	repo, history := newHistoryRepo(), &fakeHistory{}
	svc, _ := historyService(repo, history)

	if _, err := svc.ProcessRefund(context.Background(), 7, 5, domain.RefundInput{OrderID: 70, Amount: 4.5, Reason: "cold", Approval: "override"}); err != nil {
		t.Fatal(err)
	}
	line := onlyLine(t, history)
	state := after(t, line)
	if line.Action != poshistory.ActionOrderRefunded || line.Key != "order.refunded:70:55" || line.Reason != "cold" {
		t.Fatalf("line = %+v", line)
	}
	if state["amount"] != 4.5 || state["refund_id"] != float64(55) || state["approval"] != "override" {
		t.Fatalf("after = %v", state)
	}
}

func TestItemVoidSaysWhetherItHadGoneToTheKitchen(t *testing.T) {
	cases := []struct {
		name   string
		order  domain.OrderStatus
		item   domain.ItemStatus
		kitchn bool
	}{
		{"sent order", domain.OrderStatusPreparing, domain.ItemStatusPending, true},
		{"item being made", domain.OrderStatusPending, domain.ItemStatusPreparing, true},
		{"not sent", domain.OrderStatusPending, domain.ItemStatusPending, false},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			repo, history := newHistoryRepo(), &fakeHistory{}
			repo.order.Status = tc.order
			repo.order.Items[0].Status = tc.item
			svc, _ := historyService(repo, history)

			if err := svc.VoidOrderItem(context.Background(), 7, 70, 701); err != nil {
				t.Fatal(err)
			}
			line := onlyLine(t, history)
			raw, _ := poshistory.State(line.Before)
			var before map[string]any
			if err := json.Unmarshal(raw, &before); err != nil {
				t.Fatal(err)
			}
			// The order's own fields stay at the top, as on every order line,
			// and the item has its own key in both states.
			item, _ := before["item"].(map[string]any)
			if before["order_number"] != "A-12" || before["total"] != float64(30) ||
				item["name"] != "Latte" || item["quantity"] != float64(2) || item["total"] != float64(10) {
				t.Fatalf("before = %v", before)
			}
			voided, _ := after(t, line)["item"].(map[string]any)
			if voided["status"] != "cancelled" || voided["name"] != "Latte" {
				t.Fatalf("after item = %v", voided)
			}
			if got := item["after_kitchen"] == true; got != tc.kitchn {
				t.Fatalf("after_kitchen = %v, want %v", got, tc.kitchn)
			}
			if line.Key != "order.item_voided:70:701" {
				t.Fatalf("key = %q", line.Key)
			}
		})
	}
}

func TestEveryOrderChangeWritesItsLine(t *testing.T) {
	ctx := context.Background()
	cases := []struct {
		action string
		change func(*Service) error
		check  func(*testing.T, poshistory.Event)
	}{
		{poshistory.ActionOrderDiscounted, func(s *Service) error {
			// The POS sends "percent"; the History names it "percentage".
			return s.ApplyDiscount(ctx, 7, 5, domain.DiscountInput{OrderID: 70, DiscountType: "percent", DiscountValue: 10, Reason: "regular"})
		}, func(t *testing.T, line poshistory.Event) {
			state := after(t, line)
			if line.Reason != "regular" || state["discount_amount"] != float64(3) || state["total"] != float64(27) || state["discount_type"] != "percentage" {
				t.Fatalf("line = %+v, after = %v", line, state)
			}
		}},
		{poshistory.ActionOrderSplit, func(s *Service) error {
			_, err := s.SplitOrder(ctx, 7, 70, [][]int64{{701}, {702}})
			return err
		}, func(t *testing.T, line poshistory.Event) {
			state := after(t, line)
			if ids, _ := state["into_order_ids"].([]any); len(ids) != 2 || ids[0] != float64(81) {
				t.Fatalf("into = %v", state)
			}
			if state["order_number"] != "A-12" {
				t.Fatalf("a split keeps the order's own fields at the top: %v", state)
			}
		}},
		{poshistory.ActionOrderMoved, func(s *Service) error {
			return s.TransferTable(ctx, 7, 70, 12)
		}, func(t *testing.T, line poshistory.Event) {
			raw, _ := poshistory.State(line.Before)
			var before map[string]any
			_ = json.Unmarshal(raw, &before)
			moved := after(t, line)
			if before["table_id"] != float64(11) || before["table_name"] != "Terrace 1" ||
				moved["table_id"] != float64(12) || moved["table_name"] != "Window 2" {
				t.Fatalf("before = %v, after = %v", before, moved)
			}
		}},
		{poshistory.ActionOrderChanged, func(s *Service) error {
			return s.ResumeOrder(ctx, 7, 5, 70, domain.OrderInput{Items: []domain.OrderItemInput{
				{MenuItemID: 1, Name: "Latte", Quantity: 3, UnitPrice: 5},
			}})
		}, func(t *testing.T, line poshistory.Event) {
			state := after(t, line)
			removed, _ := json.Marshal(state["removed_items"])
			added, _ := json.Marshal(state["added_items"])
			if string(removed) != `[{"name":"Cake","quantity":1}]` || string(added) != `[{"name":"Latte","quantity":1}]` {
				t.Fatalf("removed = %s, added = %s", removed, added)
			}
		}},
	}
	for _, tc := range cases {
		t.Run(tc.action, func(t *testing.T) {
			repo, history := newHistoryRepo(), &fakeHistory{}
			svc, _ := historyService(repo, history)
			if err := tc.change(svc); err != nil {
				t.Fatal(err)
			}
			line := onlyLine(t, history)
			if line.Action != tc.action || line.EntityType != poshistory.EntityOrder || line.EmployeeID != 42 {
				t.Fatalf("line = %+v", line)
			}
			if err := line.Validate(); err != nil {
				t.Fatal(err)
			}
			tc.check(t, line)
		})
	}
}

func TestRepeatedDiscountsGetTheirOwnKeys(t *testing.T) {
	repo, history := newHistoryRepo(), &fakeHistory{}
	svc, _ := historyService(repo, history)
	input := domain.DiscountInput{OrderID: 70, DiscountType: "fixed", DiscountValue: 1}
	for range 2 {
		if err := svc.ApplyDiscount(context.Background(), 7, 5, input); err != nil {
			t.Fatal(err)
		}
	}
	if len(history.events) != 2 || history.events[0].Key == history.events[1].Key {
		t.Fatalf("keys = %v", history.events)
	}
}

func TestAnOrderWithNoLocationChangesWithoutALine(t *testing.T) {
	repo, history := newHistoryRepo(), &fakeHistory{}
	repo.order.LocationID = 0
	svc, asked := historyService(repo, history)

	if err := svc.VoidOrder(context.Background(), 7, 70, "x", ""); err != nil {
		t.Fatal(err)
	}
	if repo.writes != 1 || len(history.events) != 0 || len(*asked) != 0 {
		t.Fatalf("writes = %d, lines = %d, asked = %v", repo.writes, len(history.events), *asked)
	}
}

func TestWithoutHistoryOrdersChangeAsBefore(t *testing.T) {
	repo := newHistoryRepo()
	if err := NewService(repo, nil).VoidOrder(context.Background(), 7, 70, "x", ""); err != nil {
		t.Fatal(err)
	}
	if repo.writes != 1 {
		t.Fatalf("writes = %d", repo.writes)
	}
}

func TestSavingAnOrderUnchangedWritesNoLine(t *testing.T) {
	repo, history := newHistoryRepo(), &fakeHistory{}
	svc, _ := historyService(repo, history)

	err := svc.ResumeOrder(context.Background(), 7, 5, 70, domain.OrderInput{Items: []domain.OrderItemInput{
		{MenuItemID: 2, Name: "Cake", Quantity: 1, UnitPrice: 20},
		{MenuItemID: 1, Name: "Latte", Quantity: 1, UnitPrice: 5},
		{MenuItemID: 1, Name: "Latte", Quantity: 1, UnitPrice: 5},
	}})
	if err != nil {
		t.Fatal(err)
	}
	if len(history.events) != 0 {
		t.Fatalf("lines = %+v, want none for a save that changed nothing", history.events)
	}
}

func TestItemChangesCountQuantitiesNotLines(t *testing.T) {
	before := []domain.OrderItem{
		{MenuItemID: 1, Name: "Latte", Quantity: 1, UnitPrice: 5},
		{MenuItemID: 1, Name: "Latte", Quantity: 1, UnitPrice: 5},
		{MenuItemID: 2, Name: "Cake", Quantity: 1, Status: domain.ItemStatusCancelled},
		{MenuItemID: 3, Name: "Tea", Quantity: 2},
	}
	after := []domain.OrderItem{{MenuItemID: 1, Name: "Latte", Quantity: 1, UnitPrice: 5}, {MenuItemID: 4, Name: "Juice", Quantity: 1}}
	assertChanges(t, before, after, `[{"name":"Latte","quantity":1},{"name":"Tea","quantity":2}] [{"name":"Juice","quantity":1}]`)
}

func TestItemChangesKeepItemsThatShareANameApart(t *testing.T) {
	// Two products called "Coffee", and the same latte with an extra shot
	// (another unit price) or another note: each swap is a change.
	before := []domain.OrderItem{
		{MenuItemID: 1, Name: "Coffee", Quantity: 1, UnitPrice: 3},
		{MenuItemID: 5, Name: "Latte", Quantity: 1, UnitPrice: 5},
		{MenuItemID: 6, Name: "Tea", Quantity: 1, UnitPrice: 2},
	}
	after := []domain.OrderItem{
		{MenuItemID: 9, Name: "Coffee", Quantity: 1, UnitPrice: 3},
		{MenuItemID: 5, Name: "Latte", Quantity: 1, UnitPrice: 5.5},
		{MenuItemID: 6, Name: "Tea", Quantity: 1, UnitPrice: 2, Notes: "no sugar"},
	}
	assertChanges(t, before, after,
		`[{"name":"Coffee","quantity":1},{"name":"Latte","quantity":1},{"name":"Tea","quantity":1}] `+
			`[{"name":"Coffee","quantity":1},{"name":"Latte","quantity":1},{"name":"Tea","quantity":1}]`)
}

func assertChanges(t *testing.T, before, after []domain.OrderItem, want string) {
	t.Helper()
	removed, added := itemChanges(before, after)
	gotRemoved, _ := json.Marshal(removed)
	gotAdded, _ := json.Marshal(added)
	if got := string(gotRemoved) + " " + string(gotAdded); got != want {
		t.Fatalf("changes = %s, want %s", got, want)
	}
}

func TestEveryOrderLineSaysItsCurrency(t *testing.T) {
	repo, history := newHistoryRepo(), &fakeHistory{}
	repo.currency = "LBP"
	svc, _ := historyService(repo, history)

	if err := svc.VoidOrder(context.Background(), 7, 70, "x", ""); err != nil {
		t.Fatal(err)
	}
	line := onlyLine(t, history)
	raw, _ := poshistory.State(line.Before)
	var before map[string]any
	_ = json.Unmarshal(raw, &before)
	if before["currency"] != "LBP" || after(t, line)["currency"] != "LBP" {
		t.Fatalf("before = %v, after = %v", before, after(t, line))
	}
}

func TestAnUnreadableCurrencyStillWritesTheLine(t *testing.T) {
	repo, history := newHistoryRepo(), &fakeHistory{}
	svc, _ := historyService(repo, history)

	if err := svc.VoidOrder(context.Background(), 7, 70, "x", ""); err != nil {
		t.Fatal(err)
	}
	if _, set := after(t, onlyLine(t, history))["currency"]; set {
		t.Fatal("a line with no currency read must not claim one")
	}
}

func TestOtherWithoutANoteIsRefusedBeforeAnythingHappens(t *testing.T) {
	long := strings.Repeat("é", domain.MaxReasonLength+1)
	cases := map[string]func(*Service) error{
		"void, other, no note": func(s *Service) error {
			return s.VoidOrder(context.Background(), 7, 70, poshistory.ReasonOther, "   ")
		},
		"refund, other, no note": func(s *Service) error {
			_, err := s.ProcessRefund(context.Background(), 7, 5, domain.RefundInput{OrderID: 70, Amount: 4, Reason: poshistory.ReasonOther})
			return err
		},
		"refund, reason too long": func(s *Service) error {
			_, err := s.ProcessRefund(context.Background(), 7, 5, domain.RefundInput{OrderID: 70, Amount: 4, Reason: long})
			return err
		},
		"discount, other, no note": func(s *Service) error {
			return s.ApplyDiscount(context.Background(), 7, 5, domain.DiscountInput{OrderID: 70, DiscountType: "fixed", DiscountValue: 1, Reason: poshistory.ReasonOther})
		},
		"discount, note too long": func(s *Service) error {
			return s.ApplyDiscount(context.Background(), 7, 5, domain.DiscountInput{OrderID: 70, DiscountType: "fixed", DiscountValue: 1, Reason: "promotion", Note: strings.Repeat("n", domain.MaxNoteLength+1)})
		},
	}
	for name, change := range cases {
		t.Run(name, func(t *testing.T) {
			repo, history := newHistoryRepo(), &fakeHistory{}
			svc, asked := historyService(repo, history)
			var refused *domain.ReasonError
			if err := change(svc); !errors.As(err, &refused) {
				t.Fatalf("err = %v, want a reason refusal", err)
			}
			if repo.writes != 0 || len(history.events) != 0 || len(*asked) != 0 {
				t.Fatalf("writes = %d, lines = %d, actor asked = %v; want nothing", repo.writes, len(history.events), *asked)
			}
		})
	}
}

func TestRefundAndDiscountLinesKeepTheNote(t *testing.T) {
	repo, history := newHistoryRepo(), &fakeHistory{}
	svc, _ := historyService(repo, history)
	if _, err := svc.ProcessRefund(context.Background(), 7, 5, domain.RefundInput{OrderID: 70, Amount: 4, Reason: poshistory.ReasonOther, Note: "burnt toast"}); err != nil {
		t.Fatal(err)
	}
	if err := svc.ApplyDiscount(context.Background(), 7, 5, domain.DiscountInput{OrderID: 70, DiscountType: "fixed", DiscountValue: 1, Reason: "regular_customer", Note: "Sami"}); err != nil {
		t.Fatal(err)
	}
	if len(history.events) != 2 {
		t.Fatalf("lines = %d, want 2", len(history.events))
	}
	refund, discount := history.events[0], history.events[1]
	if refund.Reason != poshistory.ReasonOther || refund.Note != "burnt toast" {
		t.Fatalf("refund line = %q / %q", refund.Reason, refund.Note)
	}
	if discount.Reason != "regular_customer" || discount.Note != "Sami" {
		t.Fatalf("discount line = %q / %q", discount.Reason, discount.Note)
	}
}

func TestTheServiceLeavesRequiringAReasonToTheContract(t *testing.T) {
	repo, history := newHistoryRepo(), &fakeHistory{}
	svc, _ := historyService(repo, history)
	if err := svc.ApplyDiscount(context.Background(), 7, 5, domain.DiscountInput{OrderID: 70, DiscountType: "fixed", DiscountValue: 1}); err != nil {
		t.Fatalf("a discount with no reason, which only the contract may refuse: %v", err)
	}
	if line := onlyLine(t, history); line.Reason != "" || line.Note != "" {
		t.Fatalf("line = %q / %q, want neither", line.Reason, line.Note)
	}
}

func TestAPaddedReasonIsKeptTrimmedEverywhere(t *testing.T) {
	long := strings.Repeat("é", domain.MaxReasonLength)
	padded := "  " + long + "   "
	changes := map[string]func(*Service) error{
		"void": func(s *Service) error {
			return s.VoidOrder(context.Background(), 7, 70, padded, " table 4 ")
		},
		"refund": func(s *Service) error {
			_, err := s.ProcessRefund(context.Background(), 7, 5, domain.RefundInput{OrderID: 70, Amount: 4, Reason: padded, Note: " table 4 "})
			return err
		},
		"discount": func(s *Service) error {
			return s.ApplyDiscount(context.Background(), 7, 5, domain.DiscountInput{OrderID: 70, DiscountType: "fixed", DiscountValue: 1, Reason: padded, Note: " table 4 "})
		},
	}
	for name, change := range changes {
		t.Run(name, func(t *testing.T) {
			repo, history := newHistoryRepo(), &fakeHistory{}
			svc, _ := historyService(repo, history)
			if err := change(svc); err != nil {
				t.Fatal(err)
			}
			if line := onlyLine(t, history); line.Reason != long || line.Note != "table 4" {
				t.Fatalf("line = %q / %q, want both trimmed", line.Reason, line.Note)
			}
		})
	}
}
