package application_test

import (
	"testing"
	"time"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/pos/storecredit/internal/domain"
)

// ledgers is a customer in two currencies, each with an account from before
// the period: invoices paid in part, a payment larger than everything owed,
// a payment made before anything was owed, and invoices voided, cancelled
// and never sent.
func (s *till) ledgers() {
	s.t.Helper()
	november := func(day int) time.Time { return time.Date(2026, 11, day, 10, 0, 0, 0, time.UTC) }
	s.order(businessA, customerA, 8800401, "2026-11-20", "USD", "20.00")
	s.entry(businessA, customerA, 880411, poscontract.RegisterEntryCustomerPayment, "cash", "5.00", november(25))
	s.order(businessA, customerA, 8800402, "2026-12-02", "USD", "12.50")
	s.entry(businessA, customerA, 880412, poscontract.RegisterEntryCustomerPayment, "card", "40.00", at(5, 9))
	s.order(businessA, customerA, 8800403, "2026-12-07", "USD", "100.00")
	s.entry(businessA, customerA, 880413, poscontract.RegisterEntryCustomerPayment, "omt", "30.00", at(8, 9))
	for id, status := range map[int64]string{8800404: "void", 8800405: "cancelled", 8800406: "draft"} {
		s.order(businessA, customerA, id, "2026-12-09", "USD", "55.00")
		s.exec(`UPDATE finance_invoices SET status = ? WHERE business_id = ? AND source_id = ?`, status, businessA, id)
	}

	s.entryIn(businessA, customerA, 880421, poscontract.RegisterEntryCustomerPayment, "cash", "LBP", "900000", november(22))
	s.order(businessA, customerA, 8800421, "2026-12-03", "LBP", "2000000")
	s.entryIn(businessA, customerA, 880422, poscontract.RegisterEntryCustomerPayment, "whish", "LBP", "500000", at(4, 9))
}

func TestStatement_MatchesFinanceAndTheLedgerInEveryPeriod(t *testing.T) {
	s := newTill(t)
	s.ledgers()

	got := s.read(businessA, customerA, "2026-12-01", "")
	if len(got) != 2 || got[0].Currency != "LBP" || got[1].Currency != "USD" {
		t.Fatalf("statements = %+v, want LBP then USD", got)
	}
	lira, usd := got[0], got[1]
	if lira.Opening != amount(t, "-900000") || lira.Owed != amount(t, "1500000") || lira.Credit != amount(t, "900000") {
		t.Errorf("LBP opening %s, owed %s, credit %s; want -900000, 1500000 and 900000", lira.Opening, lira.Owed, lira.Credit)
	}
	wantLines(t, lira, []string{
		`2026-12-03 order "A-8800421" "" 2000000.00 1100000.00`,
		`2026-12-04 payment "" "whish" -500000.00 600000.00`,
	})
	if usd.Opening != amount(t, "15") || usd.Owed != amount(t, "70") || usd.Credit != amount(t, "12.50") {
		t.Errorf("USD opening %s, owed %s, credit %s; want 15, 70 and 12.50", usd.Opening, usd.Owed, usd.Credit)
	}
	wantLines(t, usd, []string{
		`2026-12-02 order "A-8800402" "" 12.50 27.50`,
		`2026-12-05 payment "" "card" -40.00 -12.50`,
		`2026-12-07 order "A-8800403" "" 100.00 87.50`,
		`2026-12-08 payment "" "omt" -30.00 57.50`,
	})

	// A period that runs to now ends on what Finance and the ledger say. One
	// that ended closes where the rest, which does run to now, opens.
	byCurrency := func(from, to string) map[string]domain.Statement {
		out := map[string]domain.Statement{}
		for _, st := range s.read(businessA, customerA, from, to) {
			out[st.Currency] = st
			running := st.Opening
			for _, l := range st.Lines {
				if running += l.Amount; l.Balance != running {
					t.Errorf("%s to %s in %s: line %+v leaves %s", from, to, st.Currency, l, running)
				}
			}
			if running != st.Closing || st.Closing != st.Owed-st.Credit {
				t.Errorf("%s to %s in %s: the lines add up to %s, want %s, which is %s less %s", from, to, st.Currency, running, st.Closing, st.Owed, st.Credit)
			}
		}
		return out
	}
	for _, from := range []string{"2026-11-01", "2026-11-23", "2026-12-04", "2026-12-06"} {
		for code, st := range byCurrency(from, "") {
			if owed, credit := amount(t, s.financeOwes(customerA, code)), balance(t, s.credit, businessA, customerA, code); st.Owed != owed || st.Credit != credit {
				t.Errorf("%s to now in %s: owed %s and credit %s; Finance collects %s and the ledger holds %s", from, code, st.Owed, st.Credit, owed, credit)
			}
		}
		for _, to := range []string{"2026-12-06", "2026-12-08"} {
			rest := byCurrency(date(t, to).AddDate(0, 0, 1).Format(time.DateOnly), "")
			for code, st := range byCurrency(from, to) {
				if rest[code].Opening != st.Closing {
					t.Errorf("%s to %s in %s closes on %s, but the rest opens on %s", from, to, code, st.Closing, rest[code].Opening)
				}
			}
		}
	}
}

// Finance keeps an invoice's currency as it was typed, so one customer can
// have "usd" and "USD" invoices. They are one account.
func TestStatement_OneAccountHoweverTheCurrencyIsTyped(t *testing.T) {
	s := newTill(t)
	s.order(businessA, customerA, 8800501, "2026-11-11", "usd", "10.00")
	s.order(businessA, customerA, 8800502, "2026-11-10", "USD", "20.00")
	// Settles the invoice due first, the one typed in capitals.
	s.entry(businessA, customerA, 880511, poscontract.RegisterEntryCustomerPayment, "cash", "5.00", time.Date(2026, 11, 12, 10, 0, 0, 0, time.UTC))

	got := s.read(businessA, customerA, "2026-12-01", "")
	if len(got) != 1 || got[0].Opening != amount(t, "25") || got[0].Owed != amount(t, "25") {
		t.Fatalf("statements = %+v, want one opening on the 25.00 still owed", got)
	}
}

// The till collects an invoice dated later as soon as it is sent. Leaving it
// off a statement that runs to now would show its payment as money held for
// the customer, which nobody holds.
func TestStatement_AnInvoiceDatedLaterStaysWithItsPayment(t *testing.T) {
	s := newTill(t)
	s.order(businessA, customerA, 8800601, "2100-01-05", "USD", "45.00")
	s.entry(businessA, customerA, 880611, poscontract.RegisterEntryCustomerPayment, "cash", "45.00", at(5, 9))

	got := s.read(businessA, customerA, "2026-12-01", "")
	if len(got) != 1 || got[0].Closing != 0 || got[0].Owed != 0 || got[0].Credit != 0 {
		t.Fatalf("statements = %+v, want nothing owed and nothing held", got)
	}
	wantLines(t, got[0], []string{
		`2026-12-05 payment "" "cash" -45.00 -45.00`,
		`2100-01-05 order "A-8800601" "" 45.00 0.00`,
	})
	if credit := balance(t, s.credit, businessA, customerA, "USD"); credit != 0 {
		t.Errorf("the ledger holds %s, want nothing", credit)
	}
}
