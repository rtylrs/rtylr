package application_test

import (
	"context"
	"errors"
	"fmt"
	"testing"
	"time"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/pos/storecredit/internal/application"
	"github.com/voxire/onion/internal/modules/pos/storecredit/internal/domain"
	"github.com/voxire/onion/internal/modules/pos/storecredit/internal/infrastructure"
)

// financeOwes is what Finance's receivables say a customer owes: the amount
// due it keeps on the invoices it still collects.
func (s *till) financeOwes(customerID int64, code string) string {
	s.t.Helper()
	var due string
	if err := s.db.QueryRow(`SELECT COALESCE(SUM(amount_due), 0) FROM finance_invoices
		WHERE business_id = ? AND customer_id = ? AND currency = ? AND status IN ('sent', 'viewed', 'partial', 'overdue')`,
		businessA, customerID, code).Scan(&due); err != nil {
		s.t.Fatal(err)
	}
	return due
}

// Finance collects an invoice only while it is sent, viewed, partial or
// overdue. One closed any other way owes nothing, whatever it still has
// written as due, and money paid on it stays on the statement.
func TestStatement_OwesWhatFinanceCollects(t *testing.T) {
	const closed = `UPDATE finance_invoices SET status = ? WHERE business_id = ? AND source_id = 8800701`
	paid := func(s *till) {
		s.entry(businessA, customerA, 880711, poscontract.RegisterEntryCustomerPayment, "cash", "40.00", at(5, 9))
	}
	partPaid := []string{
		`2026-12-02 order "A-8800701" "" 40.00 40.00`,
		`2026-12-05 payment "" "cash" -40.00 0.00`,
	}
	for _, tc := range []struct {
		name      string
		setup     func(s *till)
		want      []string
		cancelled bool
	}{
		{"marked paid without a payment", func(s *till) { s.exec(closed, "paid", businessA) }, nil, false},
		{"marked paid after a part payment", func(s *till) { paid(s); s.exec(closed, "paid", businessA) }, partPaid, false},
		{"voided after a part payment", func(s *till) { paid(s); s.exec(closed, "void", businessA) }, partPaid, true},
		{"cancelled after a part payment", func(s *till) { paid(s); s.exec(closed, "cancelled", businessA) }, partPaid, true},
		// Payments were once saved apart from the invoice's own total, so an old
		// invoice can have received more than it has written as paid.
		{"voided with a payment its total missed", func(s *till) {
			paid(s)
			s.exec(closed, "void", businessA)
			s.exec(`UPDATE finance_invoices SET amount_paid = 15 WHERE business_id = ? AND source_id = 8800701`, businessA)
		}, partPaid, true},
	} {
		t.Run(tc.name, func(t *testing.T) {
			s := newTill(t)
			s.order(businessA, customerA, 8800701, "2026-12-02", "USD", "100.00")
			tc.setup(s)
			if due := s.financeOwes(customerA, "USD"); due != "0.00" {
				t.Fatalf("Finance collects %s, want nothing", due)
			}
			got := s.read(businessA, customerA, "2026-12-01", "")
			if tc.want == nil {
				if len(got) != 0 {
					t.Fatalf("statements = %+v, want none", got)
				}
				return
			}
			if len(got) != 1 || got[0].Owed != 0 || got[0].Closing != 0 {
				t.Fatalf("statements = %+v, want nothing owed", got)
			}
			wantLines(t, got[0], tc.want)
			if order, payment := got[0].Lines[0], got[0].Lines[1]; order.Cancelled != tc.cancelled || payment.Cancelled {
				t.Errorf("cancelled: order %t and payment %t, want %t and false", order.Cancelled, payment.Cancelled, tc.cancelled)
			}
			if later := s.read(businessA, customerA, "2026-12-06", ""); len(later) != 0 {
				t.Fatalf("the period after = %+v, want nothing carried over", later)
			}
		})
	}
}

// skewedFinance answers with a due Finance does not have, for the first reads.
type skewedFinance struct {
	poscontract.CustomerAccountReader
	currency string
	wrong    int
	reads    int
}

func (f *skewedFinance) CustomerAccount(ctx context.Context, businessID, customerID int64, period poscontract.CustomerAccountPeriod) (poscontract.CustomerAccount, error) {
	account, err := f.CustomerAccountReader.CustomerAccount(ctx, businessID, customerID, period)
	if f.reads++; f.reads > f.wrong || err != nil {
		return account, err
	}
	for i := range account.Totals {
		if account.Totals[i].Currency == f.currency {
			account.Totals[i].DueNow = "999.00"
			return account, nil
		}
	}
	account.Totals = append(account.Totals, poscontract.CustomerAccountTotal{
		Currency: f.currency, ChargedBefore: "0", PaidBefore: "0", Charged: "0", Paid: "0", DueNow: "999.00",
	})
	return account, nil
}

func (s *till) readSkewed(f *skewedFinance, to string) (application.CustomerStatement, error) {
	s.t.Helper()
	f.CustomerAccountReader = s.finance
	statements := application.NewStatementService(s.credit, infrastructure.NewRepository(s.db))
	statements.SetSources(f, func(context.Context, int64, int64) (string, string, error) { return "A", "", nil })
	return statements.Statement(context.Background(), businessA, customerA, date(s.t, "2026-12-01"), date(s.t, to))
}

// A statement that does not match the balances is read once more, as a
// payment can land between the reads, and then refused. It is never shown.
func TestStatement_IsRefusedWhenItDoesNotMatchTheBalances(t *testing.T) {
	for _, tc := range []struct {
		name      string
		currency  string
		to        string
		wrong     int
		wantReads int
		wantErr   error
	}{
		{"a lasting difference", "USD", "", 9, 2, domain.ErrStatementMismatch},
		{"a lasting difference in an ended period", "USD", "2026-12-08", 9, 2, domain.ErrStatementMismatch},
		{"a difference on the first read only", "USD", "", 1, 2, nil},
		{"a currency only Finance has", "EUR", "", 9, 2, domain.ErrStatementMismatch},
		{"no difference", "USD", "", 0, 1, nil},
	} {
		t.Run(tc.name, func(t *testing.T) {
			s := newTill(t)
			s.ledgers()
			f := &skewedFinance{currency: tc.currency, wrong: tc.wrong}
			got, err := s.readSkewed(f, tc.to)
			if !errors.Is(err, tc.wantErr) || (tc.wantErr == nil) != (err == nil) {
				t.Fatalf("err = %v, want %v", err, tc.wantErr)
			}
			if f.reads != tc.wantReads {
				t.Errorf("read Finance %d times, want %d", f.reads, tc.wantReads)
			}
			if tc.wantErr != nil {
				if len(got.Statements) != 0 {
					t.Errorf("a refused statement still says %+v", got.Statements)
				}
				return
			}
			if want := s.read(businessA, customerA, "2026-12-01", ""); fmt.Sprint(got.Statements) != fmt.Sprint(want) {
				t.Errorf("statements = %+v, want %+v", got.Statements, want)
			}
		})
	}
}

// Store credit is held to the ledger's own balance in the same way.
func TestStatement_IsRefusedWhenStoreCreditDoesNotMatch(t *testing.T) {
	for _, to := range []string{"", "2026-12-08"} {
		s := newTill(t)
		s.ledgers()
		s.exec(`UPDATE pos_store_credit SET balance = balance + 1 WHERE business_id = ? AND customer_id = ? AND currency = 'USD'`, businessA, customerA)
		if _, err := s.statements.Statement(context.Background(), businessA, customerA, date(t, "2026-12-01"), date(t, to)); !errors.Is(err, domain.ErrStatementMismatch) {
			t.Errorf("to %q: err = %v, want ErrStatementMismatch", to, err)
		}
	}
}

// Store credit in a currency the customer has no changes in would be on no
// statement at all, so it has to be refused and not left out.
func TestStatement_IsRefusedWhenOnlyTheBalancesHaveACurrency(t *testing.T) {
	for _, to := range []string{"", "2026-12-08"} {
		s := newTill(t)
		s.ledgers()
		s.exec(`INSERT INTO pos_store_credit (business_id, customer_id, currency, balance) VALUES (?, ?, 'EUR', 3)`, businessA, customerA)
		if _, err := s.statements.Statement(context.Background(), businessA, customerA, date(t, "2026-12-01"), date(t, to)); !errors.Is(err, domain.ErrStatementMismatch) {
			t.Errorf("to %q: err = %v, want ErrStatementMismatch", to, err)
		}
	}
}

// noBalances is a store credit ledger whose balances cannot be read.
type noBalances struct{ *infrastructure.Repository }

func (noBalances) Balances(context.Context, int64, int64) ([]domain.Balance, error) {
	return nil, errors.New("balances are down")
}

// The customer only owes, so without the check the statement would look right.
func TestStatement_IsNotShownUnchecked(t *testing.T) {
	s := newTill(t)
	s.order(businessA, customerA, 8800701, "2026-12-02", "USD", "100.00")
	statements := application.NewStatementService(s.credit, noBalances{infrastructure.NewRepository(s.db)})
	statements.SetSources(s.finance, func(context.Context, int64, int64) (string, string, error) { return "A", "", nil })
	for _, to := range []time.Time{{}, date(t, "2026-12-08")} {
		if got, err := statements.Statement(context.Background(), businessA, customerA, date(t, "2026-12-01"), to); err == nil {
			t.Errorf("to %v: statement = %+v, want an error", to, got)
		}
	}
}
