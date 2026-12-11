package application

import (
	"context"
	"strconv"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/finance/invoices/internal/domain"
	"github.com/voxire/onion/internal/modules/finance/invoices/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

type invoiceInbox struct {
	notices  []domain.InvoiceNotice
	resolved []int64
}

func (b *invoiceInbox) Notify(_ context.Context, n domain.InvoiceNotice) error {
	b.notices = append(b.notices, n)
	return nil
}

func (b *invoiceInbox) Resolve(_ context.Context, _, invoiceID int64) error {
	b.resolved = append(b.resolved, invoiceID)
	return nil
}

// about keeps the notices for these invoices; the job also sees other tests'.
func (b *invoiceInbox) about(ids ...int64) []domain.InvoiceNotice {
	keep := map[int64]bool{}
	for _, id := range ids {
		keep[id] = true
	}
	var out []domain.InvoiceNotice
	for _, n := range b.notices {
		if keep[n.InvoiceID] {
			out = append(out, n)
		}
	}
	return out
}

func (b *invoiceInbox) wasResolved(id int64) bool {
	for _, r := range b.resolved {
		if r == id {
			return true
		}
	}
	return false
}

// The day the tests run on, far from any real invoice's due date.
var overdueToday = time.Date(2031, 5, 20, 6, 7, 0, 0, time.UTC)

func insertDueInvoice(t *testing.T, number, status string, daysLate int, amountDue float64, createdBy int64) int64 {
	t.Helper()
	db := testutil.OpenDB(t)
	ctx := context.Background()
	due := overdueToday.AddDate(0, 0, -daysLate)
	result, err := db.ExecContext(ctx, `
		INSERT INTO finance_invoices
			(owner_id, business_id, invoice_number, client_name, status, issue_date, due_date,
			 currency, total, amount_paid, amount_due, created_by)
		VALUES (?, ?, ?, 'Cedar Café', ?, ?, ?, 'USD', 500, ?, ?, NULLIF(?, 0))`,
		testutil.OwnerID, testutil.OwnerID, number, status, due.AddDate(0, 0, -30), due, 500-amountDue, amountDue, createdBy)
	if err != nil {
		t.Fatalf("insert invoice %s: %v", number, err)
	}
	id, err := result.LastInsertId()
	if err != nil {
		t.Fatalf("invoice id: %v", err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, "DELETE FROM finance_payments WHERE invoice_id = ?", id)
		_, _ = db.ExecContext(ctx, "DELETE FROM finance_invoices WHERE id = ?", id)
	})
	return id
}

func newInvoiceNotices(t *testing.T, today time.Time) (*Service, *invoiceInbox) {
	t.Helper()
	svc := NewService(infrastructure.NewRepository(testutil.OpenDB(t)), nil)
	inbox := &invoiceInbox{}
	svc.SetNotifier(inbox)
	svc.SetClock(func() time.Time { return today })
	return svc, inbox
}

func TestOverdueNoticesGoOutTheDayAfterAWeekAfterAndAMonthAfterOnceEach(t *testing.T) {
	stamp := time.Now().UnixNano()
	dayLate := insertDueInvoice(t, "TEST-OVERDUE-1-"+itoa(stamp), "sent", 1, 250.5, 9401)
	weekLate := insertDueInvoice(t, "TEST-OVERDUE-8-"+itoa(stamp), "partial", 8, 120, 0)
	monthLate := insertDueInvoice(t, "TEST-OVERDUE-31-"+itoa(stamp), "viewed", 31, 80, 0)
	between := insertDueInvoice(t, "TEST-OVERDUE-20-"+itoa(stamp), "sent", 20, 60, 0)
	longAgo := insertDueInvoice(t, "TEST-OVERDUE-90-"+itoa(stamp), "sent", 90, 60, 0)
	notYet := insertDueInvoice(t, "TEST-OVERDUE-0-"+itoa(stamp), "sent", 0, 60, 0)
	paid := insertDueInvoice(t, "TEST-OVERDUE-PAID-"+itoa(stamp), "paid", 1, 0, 0)
	draft := insertDueInvoice(t, "TEST-OVERDUE-DRAFT-"+itoa(stamp), "draft", 1, 60, 0)
	ids := []int64{dayLate, weekLate, monthLate, between, longAgo, notYet, paid, draft}

	svc, inbox := newInvoiceNotices(t, overdueToday)
	if err := svc.SendOverdueNotices(context.Background()); err != nil {
		t.Fatalf("SendOverdueNotices: %v", err)
	}
	got := map[int64]domain.InvoiceNotice{}
	for _, n := range inbox.about(ids...) {
		got[n.InvoiceID] = n
	}
	want := map[int64]int{dayLate: domain.OverdueStageDay, weekLate: domain.OverdueStageWeek, monthLate: domain.OverdueStageMonth}
	if len(got) != len(want) {
		t.Fatalf("notices for %v, want only %v", got, want)
	}
	for id, stage := range want {
		n, ok := got[id]
		if !ok || n.Stage != stage || !n.NeedsAction || n.Event != domain.InvoiceOverdue {
			t.Fatalf("invoice %d notice = %+v, want stage %d", id, n, stage)
		}
		// The new notice replaces any earlier one.
		if !inbox.wasResolved(id) {
			t.Fatalf("invoice %d's earlier notice was not cleared", id)
		}
	}
	if n := got[dayLate]; n.Amount != "250.50 USD" || n.CreatedBy != 9401 || n.Client != "Cedar Café" {
		t.Fatalf("day-late notice = %+v", n)
	}

	// A second run the same day sends nothing again.
	again, inbox2 := newInvoiceNotices(t, overdueToday)
	if err := again.SendOverdueNotices(context.Background()); err != nil {
		t.Fatalf("SendOverdueNotices again: %v", err)
	}
	if repeat := inbox2.about(ids...); len(repeat) != 0 {
		t.Fatalf("sent again: %+v", repeat)
	}

	// A week on, the day-late invoice gets its second notice.
	later, inbox3 := newInvoiceNotices(t, overdueToday.AddDate(0, 0, 6))
	if err := later.SendOverdueNotices(context.Background()); err != nil {
		t.Fatalf("SendOverdueNotices a week on: %v", err)
	}
	next := inbox3.about(dayLate)
	if len(next) != 1 || next[0].Stage != domain.OverdueStageWeek {
		t.Fatalf("a week on: %+v", next)
	}
}

func TestPaymentsAreAnnouncedAndPayingInFullClearsTheOverdueNotice(t *testing.T) {
	invoiceID := insertDueInvoice(t, "TEST-PAY-NOTICE-"+itoa(time.Now().UnixNano()), "sent", 3, 500, 9402)
	svc, inbox := newInvoiceNotices(t, overdueToday)
	ctx := context.Background()

	first, err := svc.RecordPayment(ctx, testutil.OwnerID, domain.PaymentInput{
		InvoiceID: invoiceID, Amount: 200, PaymentDate: "2031-05-20", Method: "cash", RecordedBy: 9403,
	})
	if err != nil {
		t.Fatalf("RecordPayment: %v", err)
	}
	n := inbox.about(invoiceID)
	if len(n) != 1 || n[0].Event != domain.InvoicePaymentReceived || n[0].Amount != "200.00 USD" ||
		n[0].ActorID != 9403 || n[0].CreatedBy != 9402 || n[0].PaymentID != first.ID || n[0].NeedsAction {
		t.Fatalf("payment notice = %+v", n)
	}
	if inbox.wasResolved(invoiceID) {
		t.Fatal("a part payment cleared the overdue notice")
	}

	if _, err := svc.RecordPayment(ctx, testutil.OwnerID, domain.PaymentInput{
		InvoiceID: invoiceID, Amount: 300, PaymentDate: "2031-05-20", Method: "cash", RecordedBy: 9403,
	}); err != nil {
		t.Fatalf("RecordPayment (rest): %v", err)
	}
	if !inbox.wasResolved(invoiceID) {
		t.Fatal("paying in full left the overdue notice open")
	}
}

func TestVoidingAnInvoiceClearsItsOverdueNotice(t *testing.T) {
	invoiceID := insertDueInvoice(t, "TEST-VOID-NOTICE-"+itoa(time.Now().UnixNano()), "sent", 2, 100, 0)
	svc, inbox := newInvoiceNotices(t, overdueToday)
	if err := svc.UpdateInvoiceStatus(context.Background(), testutil.OwnerID, invoiceID, domain.StatusVoid); err != nil {
		t.Fatalf("UpdateInvoiceStatus: %v", err)
	}
	if !inbox.wasResolved(invoiceID) {
		t.Fatal("a voided invoice still shows as overdue")
	}
}

func itoa(n int64) string { return strconv.FormatInt(n, 36) }
