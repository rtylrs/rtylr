package domain

import (
	"errors"
	"sort"
	"time"

	"github.com/voxire/onion/internal/platform/currency"
)

// Statement line kinds.
const (
	LineOrder        = "order"
	LineInvoice      = "invoice"
	LinePayment      = "payment"
	LineDeposit      = "deposit"
	LineCreditUsed   = "credit_used"
	LineReversal     = "reversal"
	LineCreditChange = "credit_change"
)

// ErrStatementTooLong is a period with more lines than one statement holds.
var ErrStatementTooLong = errors.New("statement period has too many lines")

// ErrStatementMismatch is a statement whose sums are not what Finance and the
// store credit ledger say the customer owes and holds.
var ErrStatementMismatch = errors.New("statement does not match the balances")

// StatementEntry is one change to a customer's account before it is placed on
// a statement. Owed is what it added to their unpaid invoices and Credit what
// it added to their store credit; one till payment can change both.
//
// Entries with the same non-empty Group are parts of one till payment and
// become one line.
type StatementEntry struct {
	Date      time.Time
	At        time.Time
	Kind      string
	Number    string
	Cancelled bool
	Method    string
	Currency  string
	Group     string
	Owed      currency.Amount
	Credit    currency.Amount
}

// StatementOpening is where one currency stood before the period.
type StatementOpening struct {
	Currency string
	Owed     currency.Amount
	Credit   currency.Amount
}

// StatementLine is one line of a statement. Amount is what it changed the
// balance by, and Balance where that left it. Cancelled is an order or invoice
// that was cancelled after it received money, with that money as its amount.
type StatementLine struct {
	Date      time.Time
	Kind      string
	Number    string
	Cancelled bool
	Method    string
	Amount    currency.Amount
	Balance   currency.Amount
}

// Statement is a customer's account in one currency. A balance is what they
// owe less the store credit they hold, so below zero the business holds their
// money.
type Statement struct {
	Currency string
	Opening  currency.Amount
	Closing  currency.Amount
	Owed     currency.Amount
	Credit   currency.Amount
	Lines    []StatementLine
}

// BuildStatements puts a customer's entries in order, one statement per
// currency. Currencies are never added together, and one the customer has
// neither a balance nor a line in is left out.
func BuildStatements(openings []StatementOpening, entries []StatementEntry) []Statement {
	byCurrency := map[string]*Statement{}
	get := func(code string) *Statement {
		code = currency.Normalize(code)
		s, ok := byCurrency[code]
		if !ok {
			s = &Statement{Currency: code}
			byCurrency[code] = s
		}
		return s
	}
	for _, o := range openings {
		s := get(o.Currency)
		s.Owed += o.Owed
		s.Credit += o.Credit
		s.Opening = s.Owed - s.Credit
		s.Closing = s.Opening
	}

	entries = mergeGroups(entries)
	sort.SliceStable(entries, func(i, j int) bool {
		if !entries[i].Date.Equal(entries[j].Date) {
			return entries[i].Date.Before(entries[j].Date)
		}
		return entries[i].At.Before(entries[j].At)
	})
	for _, e := range entries {
		s := get(e.Currency)
		s.Owed += e.Owed
		s.Credit += e.Credit
		s.Closing = s.Owed - s.Credit
		s.Lines = append(s.Lines, StatementLine{
			Date: e.Date, Kind: e.Kind, Number: e.Number, Cancelled: e.Cancelled, Method: e.Method,
			Amount: e.Owed - e.Credit, Balance: s.Closing,
		})
	}

	out := make([]Statement, 0, len(byCurrency))
	for _, s := range byCurrency {
		if len(s.Lines) == 0 && s.Owed == 0 && s.Credit == 0 {
			continue
		}
		out = append(out, *s)
	}
	sort.Slice(out, func(i, j int) bool { return out[i].Currency < out[j].Currency })
	return out
}

// mergeGroups joins the parts of each till payment into one entry, at the
// place of the first part.
func mergeGroups(entries []StatementEntry) []StatementEntry {
	type key struct{ group, currency string }
	at := map[key]int{}
	out := make([]StatementEntry, 0, len(entries))
	for _, e := range entries {
		if e.Group == "" {
			out = append(out, e)
			continue
		}
		k := key{e.Group, currency.Normalize(e.Currency)}
		i, seen := at[k]
		if !seen {
			at[k] = len(out)
			out = append(out, e)
			continue
		}
		out[i].Owed += e.Owed
		out[i].Credit += e.Credit
		if e.At.Before(out[i].At) {
			out[i].At = e.At
		}
		// Parts that settled different invoices are about no single one.
		if out[i].Number != e.Number {
			out[i].Number = ""
		}
		if out[i].Method == "" {
			out[i].Method = e.Method
		}
	}
	return out
}

// CreditSum is what one currency's store credit changes add up to, before the
// period and in all.
type CreditSum struct {
	Currency string
	Before   currency.Amount
	Total    currency.Amount
}

// CreditChange is one store credit change as a statement reads it. HappenedAt
// is when the money changed hands at the till; EntryType and Method come from
// the Register entry that recorded it, if one did.
type CreditChange struct {
	Type       string
	Currency   string
	Amount     currency.Amount
	ClientRef  string
	OrderID    int64
	HappenedAt time.Time
	RecordedAt time.Time
	EntryType  string
	Method     string
}
