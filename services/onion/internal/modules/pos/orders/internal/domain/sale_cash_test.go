package domain

import (
	"errors"
	"strings"
	"testing"

	"github.com/voxire/onion/internal/platform/currency"
)

// A dollar business that takes lira and dinars, with the server's rates.
func lebanonQuotes(code string) (currency.Quote, error) {
	base := currency.Currency{Code: "USD", MinorUnits: 2}
	q := currency.Quote{Base: base, RateGapReviewPercent: "5"}
	switch code {
	case "USD":
		q.Currency, q.Accepted, q.Rate = base, true, "1"
	case "LBP":
		q.Currency, q.Accepted, q.Rate = currency.Currency{Code: "LBP", MinorUnits: 2}, true, "89500"
	case "KWD":
		q.Currency, q.Accepted, q.Rate = currency.Currency{Code: "KWD", MinorUnits: 3}, true, "0.3075"
	default:
		q.Currency = currency.Currency{Code: code, MinorUnits: 2}
	}
	return q, nil
}

func cents(t *testing.T, value string) currency.Amount {
	t.Helper()
	a, err := currency.ParseAmount(value)
	if err != nil {
		t.Fatal(err)
	}
	return a
}

// A $10 sale paid with 1,000,000 lira gets $1.17 back in dollars: the lira
// are worth $11.17318..., so $1.17 leaves the drawer whole, and $1.18 would
// give away more than the customer paid.
func TestSaleCashPaidInLiraWithChangeInDollars(t *testing.T) {
	cash, err := DecideSaleCash("USD", "",
		[]SaleCashInput{{Currency: "lbp", Amount: 1_000_000}},
		[]SaleCashInput{{Currency: "USD", Amount: 1.17}},
		lebanonQuotes)
	if err != nil {
		t.Fatalf("DecideSaleCash: %v", err)
	}
	if len(cash.Lines) != 2 || cash.Lines[0].Currency != "LBP" || cash.Lines[0].Direction != SaleCashTendered ||
		cash.Lines[0].ExchangeRate != "89500" || cash.Lines[1].Direction != SaleCashChange || cash.OrderRate != "1" {
		t.Fatalf("lines %+v order rate %s", cash.Lines, cash.OrderRate)
	}
	if err := cash.Covers(cents(t, "10")); err != nil {
		t.Fatalf("$1.17 change: %v", err)
	}

	tooMuch, _ := DecideSaleCash("USD", "",
		[]SaleCashInput{{Currency: "LBP", Amount: 1_000_000}},
		[]SaleCashInput{{Currency: "USD", Amount: 1.18}},
		lebanonQuotes)
	if err := tooMuch.Covers(cents(t, "10")); !errors.Is(err, ErrSaleCashShort) {
		t.Fatalf("$1.18 change: err = %v, want ErrSaleCashShort", err)
	}
}

// Mixed tender: $5 and 447,500 lira pay a $10 sale exactly, with no change.
func TestSaleCashMixedDollarsAndLira(t *testing.T) {
	cash, err := DecideSaleCash("USD", "",
		[]SaleCashInput{{Currency: "USD", Amount: 5}, {Currency: "LBP", Amount: 447_500}},
		nil, lebanonQuotes)
	if err != nil {
		t.Fatal(err)
	}
	if err := cash.Covers(cents(t, "10")); err != nil {
		t.Fatalf("exact mixed tender: %v", err)
	}
	if err := cash.Covers(cents(t, "10.01")); !errors.Is(err, ErrSaleCashShort) {
		t.Fatalf("a cent short: err = %v, want ErrSaleCashShort", err)
	}
}

// A lira location sells in lira: a dollar note pays it, change comes back in
// lira, and the dinar line keeps its three decimals.
func TestSaleCashForALiraLocationWithDinars(t *testing.T) {
	cash, err := DecideSaleCash("LBP", "",
		[]SaleCashInput{{Currency: "KWD", Amount: 3.075}},
		[]SaleCashInput{{Currency: "LBP", Amount: 5_000}},
		lebanonQuotes)
	if err != nil {
		t.Fatal(err)
	}
	if cash.OrderRate != "89500" || cash.Lines[0].MinorUnits != 3 || cash.Lines[0].Amount != cents(t, "3.075") {
		t.Fatalf("order rate %s, lines %+v", cash.OrderRate, cash.Lines)
	}
	// 3.075 KWD is $10, which is 895,000 LBP; less 5,000 change is 890,000.
	if err := cash.Covers(cents(t, "890000")); err != nil {
		t.Fatalf("890,000 LBP sale: %v", err)
	}
	if err := cash.Covers(cents(t, "890000.01")); !errors.Is(err, ErrSaleCashShort) {
		t.Fatalf("a lira cent over: err = %v", err)
	}
}

// Half of the order currency's last decimal is the most a converted total may
// fall short by.
func TestSaleCashAllowsHalfTheLastDecimal(t *testing.T) {
	// 89,950 lira is $1.00503, within half a cent of a $1.01 total.
	cash, _ := DecideSaleCash("USD", "", []SaleCashInput{{Currency: "LBP", Amount: 89_950}}, nil, lebanonQuotes)
	if err := cash.Covers(cents(t, "1.01")); err != nil {
		t.Fatalf("within half a cent: %v", err)
	}
	short, _ := DecideSaleCash("USD", "", []SaleCashInput{{Currency: "LBP", Amount: 89_900}}, nil, lebanonQuotes)
	if err := short.Covers(cents(t, "1.01")); !errors.Is(err, ErrSaleCashShort) {
		t.Fatalf("$1.00447 for $1.01: err = %v, want short", err)
	}
}

// The till's own rate is kept, and a big gap marks the line without refusing
// the sale.
func TestSaleCashKeepsTheTillRateAndFlagsAGap(t *testing.T) {
	cash, err := DecideSaleCash("USD", "", []SaleCashInput{{Currency: "LBP", Amount: 800_000, ExchangeRate: "80000.00"}}, nil, lebanonQuotes)
	if err != nil {
		t.Fatal(err)
	}
	line := cash.Lines[0]
	if line.ExchangeRate != "80000" || line.ServerExchangeRate != "89500" || line.RateFlag != currency.RateFlagGap ||
		line.BaseAmount == nil || *line.BaseAmount != cents(t, "10") {
		t.Fatalf("line %+v", line)
	}
	if err := cash.Covers(cents(t, "10")); err != nil {
		t.Fatalf("valued at the till's rate: %v", err)
	}
}

func TestSaleCashRefusals(t *testing.T) {
	cases := map[string]struct {
		tendered, change []SaleCashInput
		want             error
	}{
		"change with nothing tendered": {nil, []SaleCashInput{{Currency: "USD", Amount: 1}}, ErrSaleCashInvalid},
		"a currency not taken":         {[]SaleCashInput{{Currency: "EUR", Amount: 10}}, nil, ErrSaleCashNotAccepted},
		"a fourth dinar decimal":       {[]SaleCashInput{{Currency: "KWD", Amount: 3.0751}}, nil, ErrSaleCashInvalid},
		"a third dollar decimal":       {[]SaleCashInput{{Currency: "USD", Amount: 10.005}}, nil, ErrSaleCashInvalid},
		"lira twice":                   {[]SaleCashInput{{Currency: "LBP", Amount: 1}, {Currency: "lbp", Amount: 2}}, nil, ErrSaleCashInvalid},
		"no currency":                  {[]SaleCashInput{{Amount: 1}}, nil, ErrSaleCashInvalid},
		"a zero amount":                {[]SaleCashInput{{Currency: "USD", Amount: 0}}, nil, ErrSaleCashInvalid},
		"a bad rate":                   {[]SaleCashInput{{Currency: "LBP", Amount: 1, ExchangeRate: "1e5"}}, nil, ErrSaleCashInvalid},
	}
	for name, c := range cases {
		t.Run(name, func(t *testing.T) {
			if _, err := DecideSaleCash("USD", "", c.tendered, c.change, lebanonQuotes); !errors.Is(err, c.want) {
				t.Fatalf("err = %v, want %v", err, c.want)
			}
		})
	}
	// A fourth decimal is finer than any amount the till keeps; it is too
	// many decimals, not a zero amount.
	for _, amount := range []float64{3.0751, 3.0705} {
		_, err := DecideSaleCash("USD", "", []SaleCashInput{{Currency: "KWD", Amount: amount}}, nil, lebanonQuotes)
		if err == nil || !strings.Contains(err.Error(), "more decimals") {
			t.Fatalf("KWD %v: err = %v, want too many decimals", amount, err)
		}
	}
	if cash, err := DecideSaleCash("USD", "", nil, nil, lebanonQuotes); cash != nil || err != nil {
		t.Fatalf("no lines: %+v, %v; want nil, nil", cash, err)
	}
	cash, _ := DecideSaleCash("USD", "", []SaleCashInput{{Currency: "USD", Amount: 10}}, nil, lebanonQuotes)
	if err := cash.Covers(0); !errors.Is(err, ErrSaleCashInvalid) {
		t.Fatalf("cash lines on a sale with no cash part: err = %v", err)
	}
}

// A line in the location's own currency is taken even when the business has
// not added it to its accepted list, as for Register entries.
func TestSaleCashTakesTheLocationsOwnCurrency(t *testing.T) {
	quotes := func(code string) (currency.Quote, error) {
		q, err := lebanonQuotes(code)
		if code == "EUR" {
			q.Rate = "0.92"
		}
		return q, err
	}
	cash, err := DecideSaleCash("EUR", "", []SaleCashInput{{Currency: "EUR", Amount: 9.2}}, nil, quotes)
	if err != nil {
		t.Fatalf("the location's own currency: %v", err)
	}
	if err := cash.Covers(cents(t, "9.20")); err != nil {
		t.Fatal(err)
	}
}

// A lira sale paid in dollars with dollar change has no lira line, so the
// till's rate for lira values it: a sale queued offline is valued at the rate
// the till had, not at a rate the server moved to since.
func TestSaleCashValuesTheOrderAtTheTillsRate(t *testing.T) {
	tendered := []SaleCashInput{{Currency: "USD", Amount: 20}}
	change := []SaleCashInput{{Currency: "USD", Amount: 10}}
	// At the till's 90,000, 900,000 lira is exactly $10.
	cash, err := DecideSaleCash("LBP", "90000", tendered, change, lebanonQuotes)
	if err != nil {
		t.Fatal(err)
	}
	if cash.OrderRate != "90000" {
		t.Fatalf("order rate %s, want the till's 90000", cash.OrderRate)
	}
	if err := cash.Covers(cents(t, "900000")); err != nil {
		t.Fatalf("at the till's rate: %v", err)
	}
	// At the server's 89,500 the same sale would be $10.06 and refused.
	atServer, _ := DecideSaleCash("LBP", "", tendered, change, lebanonQuotes)
	if err := atServer.Covers(cents(t, "900000")); !errors.Is(err, ErrSaleCashShort) {
		t.Fatalf("at the server's rate: err = %v, want short", err)
	}
	if _, err := DecideSaleCash("LBP", "9e4", tendered, change, lebanonQuotes); !errors.Is(err, ErrSaleCashInvalid) {
		t.Fatalf("a bad order rate: err = %v", err)
	}
}

// The rate that values the order's own currency decides whether the cash
// covers the sale, so it is kept and flagged as a line's rate is: a till that
// sends a lira rate ten times the server's is marked for a manager.
func TestSaleCashKeepsAndFlagsTheOrderRate(t *testing.T) {
	tendered := []SaleCashInput{{Currency: "USD", Amount: 1}}
	cash, err := DecideSaleCash("LBP", "900000", tendered, nil, lebanonQuotes)
	if err != nil {
		t.Fatal(err)
	}
	if cash.OrderRate != "900000" || cash.OrderServerRate != "89500" || cash.OrderRateFlag != currency.RateFlagGap {
		t.Fatalf("order rate %s, server %s, flag %q; want 900000, 89500, gap", cash.OrderRate, cash.OrderServerRate, cash.OrderRateFlag)
	}

	near, err := DecideSaleCash("LBP", "90000", tendered, nil, lebanonQuotes)
	if err != nil {
		t.Fatal(err)
	}
	if near.OrderRateFlag != "" || near.OrderServerRate != "89500" {
		t.Fatalf("a rate 0.56%% off: flag %q, server %s", near.OrderRateFlag, near.OrderServerRate)
	}

	// Without an order rate, a line in the order's currency values it, and
	// its flag is the order rate's flag.
	onLine, err := DecideSaleCash("LBP", "", []SaleCashInput{{Currency: "LBP", Amount: 900000, ExchangeRate: "99000"}}, nil, lebanonQuotes)
	if err != nil {
		t.Fatal(err)
	}
	if onLine.OrderRate != "99000" || onLine.OrderRateFlag != currency.RateFlagGap || onLine.OrderServerRate != "89500" {
		t.Fatalf("order rate from the line: %+v", onLine)
	}
}

// A till has one rate per currency: an order rate that disagrees with the
// rate of a line in the order's own currency is refused, and one that agrees
// in value is taken.
func TestSaleCashRefusesAnOrderRateThatDisagreesWithItsLine(t *testing.T) {
	lines := []SaleCashInput{{Currency: "LBP", Amount: 900000, ExchangeRate: "90000"}}
	if _, err := DecideSaleCash("LBP", "89500", lines, nil, lebanonQuotes); !errors.Is(err, ErrSaleCashInvalid) {
		t.Fatalf("a different order rate: err = %v", err)
	}
	cash, err := DecideSaleCash("LBP", "90000.00", lines, nil, lebanonQuotes)
	if err != nil {
		t.Fatalf("the same rate written differently: %v", err)
	}
	if cash.OrderRate != "90000" {
		t.Fatalf("order rate %s", cash.OrderRate)
	}
}
