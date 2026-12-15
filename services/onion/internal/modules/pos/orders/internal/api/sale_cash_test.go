package api

import (
	"context"
	"database/sql"
	"encoding/json"
	"net/http"
	"strings"
	"sync"
	"testing"

	"github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/currency"
	"github.com/voxire/onion/internal/platform/poshistory"
	"github.com/voxire/onion/internal/platform/tenant"
	"github.com/voxire/onion/internal/testutil"
	posorderspaymentsv1 "github.com/voxire/voxie/gen/go/pos/orders/payments/v1"
)

// saleCashQuotes is a dollar base for every business; business A takes lira
// and dinars, business B takes neither.
type saleCashQuotes struct{ lebanese int64 }

func (q saleCashQuotes) Quote(_ context.Context, businessID int64, code string) (currency.Quote, error) {
	base := currency.Currency{Code: "USD", MinorUnits: 2}
	out := currency.Quote{Base: base, RateGapReviewPercent: "5"}
	switch code {
	case "USD":
		out.Currency, out.Accepted, out.Rate = base, true, "1"
	case "LBP":
		out.Currency, out.Accepted, out.Rate = currency.Currency{Code: "LBP", MinorUnits: 2}, businessID == q.lebanese, "89500"
	case "KWD":
		out.Currency, out.Accepted, out.Rate = currency.Currency{Code: "KWD", MinorUnits: 3}, businessID == q.lebanese, "0.3075"
	default:
		out.Currency = currency.Currency{Code: code, MinorUnits: 2}
	}
	return out, nil
}

type saleCashHistory struct {
	mu    sync.Mutex
	lines []poshistory.Event
}

func (h *saleCashHistory) Record(_ context.Context, event poshistory.Event) error {
	if err := event.Validate(); err != nil {
		return err
	}
	h.mu.Lock()
	defer h.mu.Unlock()
	h.lines = append(h.lines, event)
	return nil
}

func (h *saleCashHistory) After(context.Context, int64, string) (json.RawMessage, bool, error) {
	return nil, false, nil
}

type saleCashTill struct {
	businessID, locationID, sessionID int64
}

func plantSaleCashTill(ctx context.Context, t *testing.T, db *sql.DB, businessID int64, locationCurrency string) saleCashTill {
	t.Helper()
	exec := func(query string, args ...any) int64 {
		t.Helper()
		res, err := db.ExecContext(ctx, query, args...)
		if err != nil {
			t.Fatalf("plant: %v", err)
		}
		id, _ := res.LastInsertId()
		return id
	}
	location := exec(`INSERT INTO pos_locations (owner_id, business_id, name, currency, is_active) VALUES (?, ?, CONCAT('SaleCash-', UUID_SHORT()), ?, TRUE)`,
		businessID, businessID, locationCurrency)
	session := exec(`INSERT INTO pos_sessions (owner_id, business_id, location_id, staff_id, status, opening_cash, opened_at) VALUES (?, ?, ?, 4195, 'open', 50.00, NOW())`,
		businessID, businessID, location)
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, `DELETE FROM pos_order_cash_lines WHERE business_id = ? AND session_id = ?`, businessID, session)
		_, _ = db.ExecContext(ctx, `DELETE FROM pos_orders WHERE business_id = ? AND session_id = ?`, businessID, session)
		_, _ = db.ExecContext(ctx, `DELETE FROM pos_sessions WHERE id = ?`, session)
		_, _ = db.ExecContext(ctx, `DELETE FROM pos_locations WHERE id = ?`, location)
	})
	return saleCashTill{businessID: businessID, locationID: location, sessionID: session}
}

func (till saleCashTill) unpaidOrder(ctx context.Context, t *testing.T, db *sql.DB, total string) int64 {
	t.Helper()
	res, err := db.ExecContext(ctx, `INSERT INTO pos_orders (owner_id, business_id, location_id, session_id, staff_id, order_number, status, payment_status, subtotal, total)
		VALUES (?, ?, ?, ?, 4195, CONCAT('SC-', UUID_SHORT()), 'pending', 'unpaid', ?, ?)`,
		till.businessID, till.businessID, till.locationID, till.sessionID, total, total)
	if err != nil {
		t.Fatalf("plant order: %v", err)
	}
	id, _ := res.LastInsertId()
	return id
}

type storedCashLine struct {
	direction, currency, amount, rate string
	serverRate, flag                  sql.NullString
	sessionID                         sql.NullInt64
}

func storedCashLines(ctx context.Context, t *testing.T, db *sql.DB, businessID, orderID int64) []storedCashLine {
	t.Helper()
	rows, err := db.QueryContext(ctx, `
		SELECT direction, currency, amount, TRIM(TRAILING '.' FROM TRIM(TRAILING '0' FROM exchange_rate)), server_exchange_rate, rate_flag, session_id
		FROM pos_order_cash_lines WHERE business_id = ? AND order_id = ? ORDER BY direction, currency`, businessID, orderID)
	if err != nil {
		t.Fatalf("read cash lines: %v", err)
	}
	defer rows.Close()
	var out []storedCashLine
	for rows.Next() {
		var l storedCashLine
		if err := rows.Scan(&l.direction, &l.currency, &l.amount, &l.rate, &l.serverRate, &l.flag, &l.sessionID); err != nil {
			t.Fatal(err)
		}
		out = append(out, l)
	}
	if err := rows.Err(); err != nil {
		t.Fatal(err)
	}
	return out
}

func paymentStatus(ctx context.Context, t *testing.T, db *sql.DB, orderID int64) string {
	t.Helper()
	var status string
	if err := db.QueryRowContext(ctx, `SELECT payment_status FROM pos_orders WHERE id = ?`, orderID).Scan(&status); err != nil {
		t.Fatal(err)
	}
	return status
}

func cashLine(code string, amount float64, rate ...string) *posorderspaymentsv1.CashLine {
	line := &posorderspaymentsv1.CashLine{Currency: code, Amount: amount}
	if len(rate) > 0 {
		line.ExchangeRate = &rate[0]
	}
	return line
}

func cashPayment(orderID int64, tendered []*posorderspaymentsv1.CashLine, change ...*posorderspaymentsv1.CashLine) *posorderspaymentsv1.ProcessPaymentRequest {
	return &posorderspaymentsv1.ProcessPaymentRequest{
		OrderId:       orderID,
		PaymentMethod: "cash",
		AmountPaid:    testutil.Float64Ptr(10),
		CashTendered:  tendered,
		ChangeGiven:   change,
	}
}

func TestSalesAndChangeInAnyCurrency(t *testing.T) {
	db := testutil.OpenDB(t)
	t.Cleanup(tenant.SetScopeResolver(sessionIsolationScopeResolver{}))
	ctx := context.Background()
	const businessB int64 = 991131
	history := &saleCashHistory{}
	svc := newOrderTestService(ctx, db).
		WithCurrencyQuotes(saleCashQuotes{lebanese: testutil.OwnerID}).
		WithHistory(history)
	payments := NewPaymentAPI(svc)

	a := plantSaleCashTill(ctx, t, db, testutil.OwnerID, "USD")
	b := plantSaleCashTill(ctx, t, db, businessB, "USD")
	ctxA := auth.WithAuthUser(ctx, posUserForBusiness(a.businessID, 4195, a.locationID, true, "pos:orders:create"))
	ctxB := auth.WithAuthUser(ctx, posUserForBusiness(b.businessID, 994195, b.locationID, true, "pos:orders:create"))

	t.Run("paid in lira, change in dollars", func(t *testing.T) {
		order := a.unpaidOrder(ctx, t, db, "10.00")
		if _, err := payments.ProcessPayment(ctxA, cashPayment(order,
			[]*posorderspaymentsv1.CashLine{cashLine("LBP", 1_000_000)}, cashLine("usd", 1.17))); err != nil {
			t.Fatalf("pay: %v", err)
		}
		lines := storedCashLines(ctx, t, db, a.businessID, order)
		if len(lines) != 2 ||
			lines[0].direction != "tendered" || lines[0].currency != "LBP" || lines[0].amount != "1000000.000" || lines[0].rate != "89500" ||
			lines[1].direction != "change" || lines[1].currency != "USD" || lines[1].amount != "1.170" ||
			!lines[0].sessionID.Valid || lines[0].sessionID.Int64 != a.sessionID {
			t.Fatalf("lines %+v", lines)
		}

		// A retried payment is refused as already paid and records nothing.
		_, err := payments.ProcessPayment(ctxA, cashPayment(order,
			[]*posorderspaymentsv1.CashLine{cashLine("LBP", 1_000_000)}, cashLine("USD", 1.17)))
		if posOrdersStatus(err) != http.StatusConflict {
			t.Fatalf("replay: %v, want 409", err)
		}
		if n := len(storedCashLines(ctx, t, db, a.businessID, order)); n != 2 {
			t.Fatalf("replay left %d lines, want 2", n)
		}
	})

	t.Run("dinars at three decimals with change in lira", func(t *testing.T) {
		order := a.unpaidOrder(ctx, t, db, "9.50")
		// 3.075 KWD is $10; 44,750 LBP back is $0.50.
		if _, err := payments.ProcessPayment(ctxA, cashPayment(order,
			[]*posorderspaymentsv1.CashLine{cashLine("KWD", 3.075)}, cashLine("LBP", 44_750))); err != nil {
			t.Fatalf("pay: %v", err)
		}
		lines := storedCashLines(ctx, t, db, a.businessID, order)
		if len(lines) != 2 || lines[0].currency != "KWD" || lines[0].amount != "3.075" || lines[1].currency != "LBP" {
			t.Fatalf("lines %+v", lines)
		}
	})

	t.Run("a till rate far from the server's is kept and flagged", func(t *testing.T) {
		order := a.unpaidOrder(ctx, t, db, "10.00")
		before := len(history.lines)
		if _, err := payments.ProcessPayment(ctxA, cashPayment(order,
			[]*posorderspaymentsv1.CashLine{cashLine("LBP", 800_000, "80000")})); err != nil {
			t.Fatalf("a gap never refuses a sale: %v", err)
		}
		lines := storedCashLines(ctx, t, db, a.businessID, order)
		if len(lines) != 1 || lines[0].rate != "80000" || lines[0].flag.String != "gap" {
			t.Fatalf("lines %+v", lines)
		}
		if len(history.lines) != before+1 {
			t.Fatalf("history lines %d, want %d", len(history.lines), before+1)
		}
		line := history.lines[len(history.lines)-1]
		if line.Action != poshistory.ActionSaleCashRateFlagged || line.BusinessID != a.businessID || line.BranchID != a.locationID ||
			line.EntityID == nil || *line.EntityID != order || line.SessionID == nil || *line.SessionID != a.sessionID {
			t.Fatalf("history line %+v", line)
		}
	})

	t.Run("a lira location is valued at the till's rate", func(t *testing.T) {
		liraTill := plantSaleCashTill(ctx, t, db, a.businessID, "LBP")
		ctxLira := auth.WithAuthUser(ctx, posUserForBusiness(a.businessID, 4195, liraTill.locationID, true, "pos:orders:create"))
		order := liraTill.unpaidOrder(ctx, t, db, "900000.00")
		req := cashPayment(order, []*posorderspaymentsv1.CashLine{cashLine("USD", 20)}, cashLine("USD", 10))
		req.AmountPaid = testutil.Float64Ptr(900_000)
		rate := "90000"
		req.OrderExchangeRate = &rate
		if _, err := payments.ProcessPayment(ctxLira, req); err != nil {
			t.Fatalf("$20 less $10 for 900,000 lira at the till's 90,000: %v", err)
		}
		lines := storedCashLines(ctx, t, db, a.businessID, order)
		if len(lines) != 2 || !lines[0].sessionID.Valid || lines[0].sessionID.Int64 != liraTill.sessionID {
			t.Fatalf("lines %+v", lines)
		}
	})

	t.Run("an order rate far from the server's is stored and flagged", func(t *testing.T) {
		liraTill := plantSaleCashTill(ctx, t, db, a.businessID, "LBP")
		ctxLira := auth.WithAuthUser(ctx, posUserForBusiness(a.businessID, 4195, liraTill.locationID, true, "pos:orders:create"))
		order := liraTill.unpaidOrder(ctx, t, db, "900000.00")
		req := cashPayment(order, []*posorderspaymentsv1.CashLine{cashLine("USD", 1)})
		req.AmountPaid = testutil.Float64Ptr(900_000)
		rate := "900000"
		req.OrderExchangeRate = &rate
		before := len(history.lines)
		if _, err := payments.ProcessPayment(ctxLira, req); err != nil {
			t.Fatalf("a gap never refuses a sale: %v", err)
		}
		var currencyCode, orderRate string
		var serverRate, flag sql.NullString
		if err := db.QueryRowContext(ctx, `
			SELECT order_currency, TRIM(TRAILING '.' FROM TRIM(TRAILING '0' FROM order_exchange_rate)),
				TRIM(TRAILING '.' FROM TRIM(TRAILING '0' FROM order_server_exchange_rate)), order_rate_flag
			FROM pos_order_cash_lines WHERE business_id = ? AND order_id = ?`, a.businessID, order).
			Scan(&currencyCode, &orderRate, &serverRate, &flag); err != nil {
			t.Fatal(err)
		}
		if currencyCode != "LBP" || orderRate != "900000" || serverRate.String != "89500" || flag.String != "gap" {
			t.Fatalf("stored order rate %s %s, server %v, flag %v", currencyCode, orderRate, serverRate, flag)
		}
		if len(history.lines) != before+1 {
			t.Fatalf("history lines %d, want %d", len(history.lines), before+1)
		}
		after, err := json.Marshal(history.lines[len(history.lines)-1].After)
		if err != nil {
			t.Fatal(err)
		}
		if !strings.Contains(string(after), `"direction":"order"`) || !strings.Contains(string(after), `"exchange_rate":"900000"`) {
			t.Fatalf("history after %s", after)
		}
	})

	t.Run("refusals leave the order unpaid", func(t *testing.T) {
		cases := map[string]*posorderspaymentsv1.ProcessPaymentRequest{
			"euros, not taken":        cashPayment(0, []*posorderspaymentsv1.CashLine{cashLine("EUR", 10)}),
			"short by a lira cent":    cashPayment(0, []*posorderspaymentsv1.CashLine{cashLine("LBP", 894_000)}),
			"change worth too much":   cashPayment(0, []*posorderspaymentsv1.CashLine{cashLine("USD", 20)}, cashLine("LBP", 900_000)),
			"a fourth dinar decimal":  cashPayment(0, []*posorderspaymentsv1.CashLine{cashLine("KWD", 3.0751)}),
			"change with no tendered": cashPayment(0, nil, cashLine("USD", 1)),
			"dollars twice":           cashPayment(0, []*posorderspaymentsv1.CashLine{cashLine("USD", 5), cashLine("USD", 5)}),
		}
		for name, req := range cases {
			t.Run(name, func(t *testing.T) {
				order := a.unpaidOrder(ctx, t, db, "10.00")
				req.OrderId = order
				if _, err := payments.ProcessPayment(ctxA, req); posOrdersStatus(err) != http.StatusBadRequest {
					t.Fatalf("err = %v, want 400", err)
				}
				if status := paymentStatus(ctx, t, db, order); status != "unpaid" {
					t.Fatalf("payment status %s, want unpaid", status)
				}
				if n := len(storedCashLines(ctx, t, db, a.businessID, order)); n != 0 {
					t.Fatalf("stored %d lines", n)
				}
			})
		}
	})

	t.Run("another business", func(t *testing.T) {
		orderA := a.unpaidOrder(ctx, t, db, "10.00")
		if _, err := payments.ProcessPayment(ctxB, cashPayment(orderA,
			[]*posorderspaymentsv1.CashLine{cashLine("USD", 10)})); posOrdersStatus(err) != http.StatusNotFound {
			t.Fatalf("business B paying A's order: %v, want 404", err)
		}
		if status := paymentStatus(ctx, t, db, orderA); status != "unpaid" {
			t.Fatalf("A's order is %s", status)
		}

		// B does not take lira, though A does.
		orderB := b.unpaidOrder(ctx, t, db, "10.00")
		if _, err := payments.ProcessPayment(ctxB, cashPayment(orderB,
			[]*posorderspaymentsv1.CashLine{cashLine("LBP", 895_000)})); posOrdersStatus(err) != http.StatusBadRequest {
			t.Fatalf("business B paying in lira: %v, want 400", err)
		}
		if _, err := payments.ProcessPayment(ctxB, cashPayment(orderB,
			[]*posorderspaymentsv1.CashLine{cashLine("USD", 20)}, cashLine("USD", 10))); err != nil {
			t.Fatalf("business B in dollars: %v", err)
		}
		lines := storedCashLines(ctx, t, db, b.businessID, orderB)
		if len(lines) != 2 {
			t.Fatalf("B's lines %+v", lines)
		}
		if n := len(storedCashLines(ctx, t, db, a.businessID, orderB)); n != 0 {
			t.Fatalf("A sees %d of B's lines", n)
		}
	})
}
