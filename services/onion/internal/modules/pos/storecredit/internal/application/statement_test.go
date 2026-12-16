package application_test

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"testing"
	"time"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/finance/invoices"
	"github.com/voxire/onion/internal/modules/pos/storecredit/internal/application"
	"github.com/voxire/onion/internal/modules/pos/storecredit/internal/domain"
	"github.com/voxire/onion/internal/modules/pos/storecredit/internal/infrastructure"
)

// till is one business with real Finance invoices, Register entries and store
// credit behind its statements.
type till struct {
	t          *testing.T
	db         *sql.DB
	credit     *application.Service
	finance    *invoices.Module
	hook       *application.RegisterEntryHook
	statements *application.StatementService
}

func newTill(t *testing.T) *till {
	t.Helper()
	svc, db := setup(t)
	clean := func() {
		for _, businessID := range []int64{businessA, businessB} {
			for _, q := range []string{
				`DELETE FROM finance_payments WHERE business_id = ?`,
				`DELETE FROM finance_customer_payments WHERE business_id = ?`,
				`DELETE it FROM finance_invoice_items it JOIN finance_invoices i ON i.id = it.invoice_id WHERE i.business_id = ?`,
				`DELETE FROM finance_invoices WHERE business_id = ?`,
				`DELETE FROM pos_cash_movements WHERE business_id = ?`,
				`DELETE FROM pos_orders WHERE business_id = ?`,
			} {
				if _, err := db.Exec(q, businessID); err != nil {
					t.Fatalf("clean: %v", err)
				}
			}
		}
	}
	clean()
	t.Cleanup(clean)
	finance := invoices.NewModule(context.Background(), db)
	finance.SetCustomerSnapshotProvider(tabCustomers{customerA: businessA, customerA2: businessA, customerB: businessB})
	statements := application.NewStatementService(svc, infrastructure.NewRepository(db))
	statements.SetSources(finance, func(_ context.Context, businessID, customerID int64) (string, string, error) {
		return fmt.Sprintf("Customer %d of %d", customerID, businessID), "+96170000001", nil
	})
	return &till{t: t, db: db, credit: svc, finance: finance, hook: application.NewRegisterEntryHook(svc, finance), statements: statements}
}

func (s *till) exec(query string, args ...any) {
	s.t.Helper()
	if _, err := s.db.Exec(query, args...); err != nil {
		s.t.Fatalf("%s: %v", query, err)
	}
}

// order puts a POS order on the customer's account.
func (s *till) order(businessID, customerID, orderID int64, on, currency, total string) {
	s.t.Helper()
	number := fmt.Sprintf("A-%d", orderID)
	s.exec(`INSERT INTO pos_orders (id, owner_id, business_id, order_number, customer_id, total) VALUES (?, ?, ?, ?, ?, ?)`,
		orderID, businessID, businessID, number, customerID, "0")
	if err := s.finance.ChargePOSOrder(context.Background(), businessID, orderID, poscontract.ChargedOrder{
		CustomerID: customerID, LocationID: 3, OrderNumber: number, Currency: currency, ChargedOn: on,
		Subtotal: total, DiscountAmount: "0.00", TaxAmount: "0.00", Total: total,
		Lines: []poscontract.ChargedOrderLine{{Description: "Latte", Quantity: "1.000", UnitPrice: total, Total: total}},
	}); err != nil {
		s.t.Fatalf("charge order %d: %v", orderID, err)
	}
}

// entry records a Register entry and runs the hook, as the till does.
func (s *till) entry(businessID, customerID, id int64, entryType, method, value string, at time.Time) {
	s.t.Helper()
	s.entryIn(businessID, customerID, id, entryType, method, "USD", value, at)
}

func (s *till) entryIn(businessID, customerID, id int64, entryType, method, code, value string, at time.Time) {
	s.t.Helper()
	s.exec(`INSERT INTO pos_cash_movements (id, business_id, branch_id, terminal_id, session_id, employee_id, type, amount, currency, payment_method, customer_id, occurred_at)
		VALUES (?, ?, 3, 1, 4, 5, ?, ?, ?, ?, ?, ?)`, id, businessID, entryType, value, code, method, customerID, at)
	e := customerEntry(businessID, customerID, id, entryType, method, value)
	e.Currency, e.OccurredAt = code, at
	if err := s.hook.RegisterEntryRecorded(context.Background(), e); err != nil {
		s.t.Fatalf("entry %d: %v", id, err)
	}
}

func (s *till) read(businessID, customerID int64, from, to string) []domain.Statement {
	s.t.Helper()
	got, err := s.statements.Statement(context.Background(), businessID, customerID, date(s.t, from), date(s.t, to))
	if err != nil {
		s.t.Fatalf("statement: %v", err)
	}
	return got.Statements
}

func date(t *testing.T, v string) time.Time {
	t.Helper()
	if v == "" {
		return time.Time{}
	}
	d, err := time.Parse(time.DateOnly, v)
	if err != nil {
		t.Fatal(err)
	}
	return d
}

func at(day, hour int) time.Time {
	return time.Date(2026, 12, day, hour, 0, 0, 0, time.UTC)
}

// fill gives customer A a month with every kind of line: orders on account,
// payments that settle them, one that leaves credit, a deposit and credit
// spent on an order.
func (s *till) fill() {
	s.t.Helper()
	s.order(businessA, customerA, 8800101, "2026-12-01", "USD", "8.88")
	s.order(businessA, customerA, 8800102, "2026-12-05", "USD", "6.00")
	s.order(businessA, customerA, 8800103, "2026-12-06", "LBP", "500000")
	s.entry(businessA, customerA, 880111, poscontract.RegisterEntryCustomerPayment, "cash", "10.00", at(10, 9))
	s.entry(businessA, customerA, 880112, poscontract.RegisterEntryCustomerPayment, "card", "20.00", at(14, 22))
	s.entry(businessA, customerA, 880113, poscontract.RegisterEntryCustomerDeposit, "whish", "7.50", at(15, 10))
	if _, _, err := s.credit.Redeem(context.Background(), businessA, application.RedeemInput{
		CustomerID: customerA, Currency: "USD", Amount: "5", OrderID: 8800101, ClientRef: "spend-1", CreatedBy: 7,
	}); err != nil {
		s.t.Fatal(err)
	}
	// Every entry reaches the server days later, as after a spell offline.
	s.exec(`UPDATE pos_store_credit_transactions SET created_at = '2026-12-20 08:00:00' WHERE business_id = ? AND register_entry_id IS NOT NULL`, businessA)
	s.exec(`UPDATE pos_store_credit_transactions SET created_at = '2026-12-16 08:00:00' WHERE business_id = ? AND client_ref = 'spend-1'`, businessA)
}

func wantLines(t *testing.T, got domain.Statement, want []string) {
	t.Helper()
	lines := make([]string, 0, len(got.Lines))
	for _, l := range got.Lines {
		lines = append(lines, fmt.Sprintf("%s %s %q %q %s %s", l.Date.Format(time.DateOnly), l.Kind, l.Number, l.Method, l.Amount.Format(2), l.Balance.Format(2)))
	}
	if fmt.Sprint(lines) != fmt.Sprint(want) {
		t.Fatalf("%s lines\n got %v\nwant %v", got.Currency, lines, want)
	}
}

// The statement reconciles everything that moved a customer's account, per
// currency: what it ends on is what Finance says is due less the store credit
// the ledger holds. The payment that left credit is one line, not two.
func TestStatement_ReconcilesOrdersPaymentsDepositsAndCredit(t *testing.T) {
	s := newTill(t)
	s.fill()
	got := s.read(businessA, customerA, "2026-12-05", "")
	if len(got) != 2 || got[0].Currency != "LBP" || got[1].Currency != "USD" {
		t.Fatalf("statements = %+v, want LBP then USD", got)
	}
	lira, usd := got[0], got[1]
	wantLines(t, lira, []string{`2026-12-06 order "A-8800103" "" 500000.00 500000.00`})
	if usd.Opening != amount(t, "8.88") {
		t.Errorf("USD opening = %s, want the 8.88 order from before the period", usd.Opening)
	}
	wantLines(t, usd, []string{
		`2026-12-05 order "A-8800102" "" 6.00 14.88`,
		`2026-12-10 payment "" "cash" -10.00 4.88`,
		`2026-12-14 payment "" "card" -20.00 -15.12`,
		`2026-12-15 deposit "" "whish" -7.50 -22.62`,
		`2026-12-16 credit_used "A-8800101" "" 5.00 -17.62`,
	})

	for _, st := range got {
		var due string
		if err := s.db.QueryRow(`SELECT COALESCE(SUM(amount_due), 0) FROM finance_invoices WHERE business_id = ? AND customer_id = ? AND currency = ?`,
			businessA, customerA, st.Currency).Scan(&due); err != nil {
			t.Fatal(err)
		}
		if st.Owed != amount(t, due) || st.Credit != balance(t, s.credit, businessA, customerA, st.Currency) {
			t.Errorf("%s owed %s and credit %s; Finance has %s due and the ledger holds %s",
				st.Currency, st.Owed, st.Credit, due, balance(t, s.credit, businessA, customerA, st.Currency))
		}
		if st.Closing != st.Owed-st.Credit {
			t.Errorf("%s closes on %s, want %s less %s", st.Currency, st.Closing, st.Owed, st.Credit)
		}
	}
}

// A period that ended is the account as it stood that day, and the next
// period opens where it closed.
func TestStatement_PeriodsJoinUp(t *testing.T) {
	s := newTill(t)
	s.fill()
	first := s.read(businessA, customerA, "2026-12-01", "2026-12-14")[1]
	if first.Opening != 0 || first.Owed != 0 || first.Credit != amount(t, "15.12") || len(first.Lines) != 4 {
		t.Fatalf("first period = %+v, want 4 lines ending with 15.12 credit", first)
	}
	next := s.read(businessA, customerA, "2026-12-15", "")[1]
	if next.Opening != first.Closing {
		t.Fatalf("next period opens on %s, want %s", next.Opening, first.Closing)
	}
	wantLines(t, next, []string{
		`2026-12-15 deposit "" "whish" -7.50 -22.62`,
		`2026-12-16 credit_used "A-8800101" "" 5.00 -17.62`,
	})
	mid := s.read(businessA, customerA, "2026-12-02", "2026-12-12")[1]
	if mid.Owed != amount(t, "4.88") || mid.Credit != 0 {
		t.Fatalf("on 12 December = %s owed and %s credit, want 4.88 and none", mid.Owed, mid.Credit)
	}
}

// Invoices never sent or cancelled are not the customer's debt, and one not
// made from an order is named by its invoice number.
func TestStatement_OnlyInvoicesTheCustomerOwes(t *testing.T) {
	s := newTill(t)
	for _, status := range []string{"draft", "void", "cancelled", "overdue"} {
		s.exec(`INSERT INTO finance_invoices (owner_id, business_id, invoice_number, client_name, customer_id, status, issue_date, due_date, currency, total, amount_due) VALUES (?, ?, ?, 'Client', ?, ?, '2026-12-02', '2026-12-30', 'USD', 45.00, 45.00)`,
			businessA, businessA, "INV-"+status, customerA, status)
	}
	got := s.read(businessA, customerA, "2026-12-01", "")
	if len(got) != 1 {
		t.Fatalf("statements = %+v", got)
	}
	wantLines(t, got[0], []string{`2026-12-02 invoice "INV-overdue" "" 45.00 45.00`})

	later := s.read(businessA, customerA, "2026-12-03", "")
	if len(later) != 1 || later[0].Opening != amount(t, "45") || later[0].Closing != amount(t, "45") {
		t.Fatalf("the day after = %+v, want 45 owed from before and nothing since", later)
	}
}

// Two businesses never see each other's customers, even where a record of
// one carries the other's customer id.
func TestStatement_StaysInItsBusiness(t *testing.T) {
	s := newTill(t)
	s.fill()
	before := fmt.Sprint(s.read(businessA, customerA, "2026-12-05", ""))

	s.order(businessB, customerB, 8800201, "2026-11-20", "USD", "99.00")
	s.order(businessB, customerB, 8800202, "2026-12-07", "USD", "77.00")
	s.entry(businessB, customerB, 880211, poscontract.RegisterEntryCustomerPayment, "cash", "50.00", at(3, 9))
	s.entry(businessB, customerB, 880212, poscontract.RegisterEntryCustomerPayment, "cash", "30.00", at(9, 9))
	s.entry(businessB, customerB, 880213, poscontract.RegisterEntryCustomerDeposit, "cash", "33.00", at(9, 10))
	s.entry(businessB, customerB, 880214, poscontract.RegisterEntryCustomerDeposit, "cash", "11.00", at(1, 10))
	for _, table := range []string{"finance_invoices", "pos_store_credit", "pos_store_credit_transactions"} {
		s.exec("UPDATE "+table+" SET customer_id = ? WHERE business_id = ?", customerA, businessB)
	}
	if after := fmt.Sprint(s.read(businessA, customerA, "2026-12-05", "")); after != before {
		t.Fatalf("business B's records changed A's statement\nbefore %s\n after %s", before, after)
	}

	// An order that is not the business's own never lends it its number.
	s.exec(`UPDATE pos_orders SET business_id = ? WHERE id = 8800102`, businessB)
	if line := s.read(businessA, customerA, "2026-12-05", "")[1].Lines[0]; line.Kind != domain.LineInvoice || line.Number == "A-8800102" {
		t.Fatalf("line = %+v, want the invoice's own number", line)
	}

	_, err := s.statements.Statement(context.Background(), businessB, customerA, date(t, "2026-12-01"), time.Time{})
	if !errors.Is(err, domain.ErrCustomerNotFound) {
		t.Fatalf("B asking for A's customer = %v, want ErrCustomerNotFound", err)
	}
}

// Another customer of the same business is on their own statement only.
func TestStatement_StaysWithItsCustomer(t *testing.T) {
	s := newTill(t)
	s.fill()
	before := fmt.Sprint(s.read(businessA, customerA, "2026-12-05", ""))
	s.order(businessA, customerA2, 8800301, "2026-12-01", "USD", "40.00")
	s.order(businessA, customerA2, 8800302, "2026-12-07", "USD", "60.00")
	s.entry(businessA, customerA2, 880311, poscontract.RegisterEntryCustomerPayment, "cash", "25.00", at(3, 9))
	s.entry(businessA, customerA2, 880312, poscontract.RegisterEntryCustomerPayment, "cash", "5.00", at(9, 9))
	s.entry(businessA, customerA2, 880313, poscontract.RegisterEntryCustomerDeposit, "cash", "3.00", at(2, 10))
	s.entry(businessA, customerA2, 880314, poscontract.RegisterEntryCustomerDeposit, "cash", "4.00", at(9, 10))
	if after := fmt.Sprint(s.read(businessA, customerA, "2026-12-05", "")); after != before {
		t.Fatalf("a neighbour changed the statement\nbefore %s\n after %s", before, after)
	}
	got := s.read(businessA, customerA2, "2026-12-05", "")
	if len(got) != 1 || got[0].Opening != amount(t, "12.00") || got[0].Owed != amount(t, "70.00") || got[0].Credit != amount(t, "7.00") {
		t.Fatalf("neighbour's statement = %+v, want 12.00 opening, 70.00 owed, 7.00 credit", got)
	}
}

func TestStatement_RefusesABackwardsPeriod(t *testing.T) {
	s := newTill(t)
	_, err := s.statements.Statement(context.Background(), businessA, customerA, date(t, "2026-12-10"), date(t, "2026-12-09"))
	if !errors.Is(err, domain.ErrInvalid) {
		t.Fatalf("backwards period = %v, want ErrInvalid", err)
	}
}

// A period with more lines than fit is refused, never cut short.
func TestStatement_NeverCutShort(t *testing.T) {
	s := newTill(t)
	s.fill()
	ctx := context.Background()
	for name, days := range map[string][2]string{
		"three charges": {"2026-12-01", "2026-12-09"}, "three payments": {"2026-12-07", "2026-12-31"},
	} {
		period := poscontract.CustomerAccountPeriod{From: date(t, days[0]), To: date(t, days[1]), Limit: 2}
		if _, err := s.finance.CustomerAccount(ctx, businessA, customerA, period); !errors.Is(err, poscontract.ErrCustomerAccountTooLong) {
			t.Fatalf("%s with room for two = %v, want ErrCustomerAccountTooLong", name, err)
		}
	}
	period := poscontract.CustomerAccountPeriod{From: date(t, "2026-12-01"), To: date(t, "2026-12-31"), Limit: 3}
	account, err := s.finance.CustomerAccount(ctx, businessA, customerA, period)
	if err != nil || len(account.Charges) != 3 || len(account.Payments) != 3 {
		t.Fatalf("account = %+v, %v; want 3 charges and 3 payments", account, err)
	}
	repo := infrastructure.NewRepository(s.db)
	if _, _, err := repo.StatementCredit(ctx, businessA, customerA, date(t, "2026-12-01"), date(t, "2027-01-01"), 2); !errors.Is(err, domain.ErrStatementTooLong) {
		t.Fatalf("three credit changes with room for two = %v, want ErrStatementTooLong", err)
	}
}
