package infrastructure_test

import (
	"context"
	"database/sql"
	"encoding/json"
	"errors"
	"testing"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/pos/orders/internal/domain"
	"github.com/voxire/onion/internal/modules/pos/orders/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

// Two businesses no other fixture uses, so outbox and session reads see only
// these rows.
const (
	onAccountBusinessID      int64 = 86201
	onAccountOtherBusinessID int64 = 86202
	onAccountCustomerID      int64 = 552201
)

func cleanOnAccount(t *testing.T, db *sql.DB) {
	t.Helper()
	for _, businessID := range []int64{onAccountBusinessID, onAccountOtherBusinessID} {
		for _, q := range []string{
			`DELETE i FROM pos_order_items i JOIN pos_orders o ON o.id = i.order_id WHERE o.business_id = ?`,
			`DELETE FROM pos_refunds WHERE business_id = ?`,
			`DELETE FROM pos_orders WHERE business_id = ?`,
			`DELETE FROM pos_sessions WHERE business_id = ?`,
			`DELETE FROM pos_locations WHERE business_id = ?`,
			`DELETE FROM pos_outbox WHERE business_id = ?`,
		} {
			if _, err := db.Exec(q, businessID); err != nil {
				t.Fatalf("clean: %v", err)
			}
		}
	}
}

func onAccountRepository(db *sql.DB) *infrastructure.Repository {
	return configuredOrderRepository(db).WithBaseCurrencyReader(func(_ context.Context, businessID int64) (string, error) {
		if businessID == onAccountOtherBusinessID {
			return "LBP", nil
		}
		return "EUR", nil
	})
}

type onAccountFixture struct {
	sessionID, locationID int64
}

func plantOnAccountFixture(t *testing.T, db *sql.DB, businessID int64, locationCurrency string) onAccountFixture {
	t.Helper()
	res, err := db.Exec(`INSERT INTO pos_locations (owner_id, business_id, name, currency) VALUES (?, ?, 'Tab cafe', ?)`,
		businessID, businessID, locationCurrency)
	if err != nil {
		t.Fatalf("plant location: %v", err)
	}
	locationID, _ := res.LastInsertId()
	res, err = db.Exec(`INSERT INTO pos_sessions (owner_id, business_id, staff_id, status, opening_cash)
		VALUES (?, ?, 1, 'open', 50.00)`, businessID, businessID)
	if err != nil {
		t.Fatalf("plant session: %v", err)
	}
	sessionID, _ := res.LastInsertId()
	return onAccountFixture{sessionID: sessionID, locationID: locationID}
}

// plantTabOrder plants an unpaid order of two coffees and a cancelled line,
// with a discount and tax so the charge must carry the till's own amounts.
func plantTabOrder(t *testing.T, db *sql.DB, businessID int64, f onAccountFixture, customerID int64) int64 {
	t.Helper()
	var customer any
	if customerID > 0 {
		customer = customerID
	}
	res, err := db.Exec(`INSERT INTO pos_orders (owner_id, business_id, session_id, location_id, order_number, status, payment_status,
			customer_id, subtotal, discount_amount, tax_amount, total)
		VALUES (?, ?, ?, ?, CONCAT('TAB-', UUID_SHORT()), 'served', 'unpaid', ?, '9.00', '1.00', '0.88', '8.88')`,
		businessID, businessID, f.sessionID, f.locationID, customer)
	if err != nil {
		t.Fatalf("plant order: %v", err)
	}
	orderID, _ := res.LastInsertId()
	for _, line := range []struct{ name, qty, price, total, status string }{
		{"Latte", "2.000", "4.50", "9.00", "served"},
		{"Muffin", "1.000", "3.00", "3.00", "cancelled"},
	} {
		if _, err := db.Exec(`INSERT INTO pos_order_items (order_id, name, quantity, unit_price, total, status) VALUES (?, ?, ?, ?, ?, ?)`,
			orderID, line.name, line.qty, line.price, line.total, line.status); err != nil {
			t.Fatalf("plant item: %v", err)
		}
	}
	return orderID
}

func chargeFact(t *testing.T, db *sql.DB, businessID, orderID int64) (poscontract.ChargedOrder, bool) {
	t.Helper()
	var payload []byte
	err := db.QueryRow(`SELECT payload FROM pos_outbox WHERE business_id = ? AND event_type = ? AND subject_type = 'pos_order' AND subject_id = ?`,
		businessID, poscontract.OrderChargedToAccountType, orderID).Scan(&payload)
	if errors.Is(err, sql.ErrNoRows) {
		return poscontract.ChargedOrder{}, false
	}
	if err != nil {
		t.Fatalf("read charge fact: %v", err)
	}
	var charge poscontract.ChargedOrder
	if err := json.Unmarshal(payload, &charge); err != nil {
		t.Fatalf("decode charge fact: %v", err)
	}
	return charge, true
}

func orderMoney(t *testing.T, db *sql.DB, businessID, orderID int64) (paymentStatus, method, amountPaid, cash string) {
	t.Helper()
	var ps, m, paid, c sql.NullString
	if err := db.QueryRow(`SELECT payment_status, payment_method, amount_paid, cash_amount FROM pos_orders WHERE business_id = ? AND id = ?`,
		businessID, orderID).Scan(&ps, &m, &paid, &c); err != nil {
		t.Fatalf("read order: %v", err)
	}
	return ps.String, m.String, paid.String, c.String
}

// An order put on account closes with nothing paid and nothing in the drawer,
// and records with the sale the exact charge Finance invoices the customer.
func TestProcessPayment_OnAccountClosesTheSaleAndRecordsTheCharge(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := onAccountRepository(db)
	ctx := context.Background()
	cleanOnAccount(t, db)
	t.Cleanup(func() { cleanOnAccount(t, db) })

	f := plantOnAccountFixture(t, db, onAccountBusinessID, "LBP")
	orderID := plantTabOrder(t, db, onAccountBusinessID, f, onAccountCustomerID)

	if err := repo.ProcessPayment(ctx, onAccountBusinessID, orderID, domain.PaymentInput{
		OrderID: orderID, PaymentMethod: domain.PaymentMethodOnAccount, AmountPaid: 8.88,
	}); err != nil {
		t.Fatalf("put on account: %v", err)
	}
	status, method, paid, cash := orderMoney(t, db, onAccountBusinessID, orderID)
	if status != "paid" || method != "on_account" || paid != "0.00" || cash != "0.00" {
		t.Errorf("order = %s/%s paid %s cash %s, want paid/on_account paid 0.00 cash 0.00", status, method, paid, cash)
	}

	charge, ok := chargeFact(t, db, onAccountBusinessID, orderID)
	if !ok {
		t.Fatal("no charge fact recorded with the sale")
	}
	if charge.CustomerID != onAccountCustomerID || charge.Currency != "LBP" || charge.LocationID != f.locationID {
		t.Errorf("charge customer %d currency %s location %d, want %d LBP %d", charge.CustomerID, charge.Currency, charge.LocationID, onAccountCustomerID, f.locationID)
	}
	if charge.Subtotal != "9.00" || charge.DiscountAmount != "1.00" || charge.TaxAmount != "0.88" || charge.Total != "8.88" {
		t.Errorf("charge amounts = %s - %s + %s = %s, want the till's 9.00 - 1.00 + 0.88 = 8.88", charge.Subtotal, charge.DiscountAmount, charge.TaxAmount, charge.Total)
	}
	if len(charge.Lines) != 1 || charge.Lines[0].Description != "Latte" || charge.Lines[0].Total != "9.00" {
		t.Errorf("charge lines = %+v, want the one served Latte line (the cancelled muffin left out)", charge.Lines)
	}
	if charge.ChargedOn == "" {
		t.Error("charge has no date")
	}

	_, cashSales, cardSales, _, totalOrders, err := repo.GetSessionTotals(ctx, onAccountBusinessID, f.sessionID)
	if err != nil {
		t.Fatalf("GetSessionTotals: %v", err)
	}
	if cashSales != 0 || cardSales != 0 || totalOrders != 1 {
		t.Errorf("session cash %g card %g orders %d, want 0, 0 and the one sale counted", cashSales, cardSales, totalOrders)
	}

	if err := repo.ProcessPayment(ctx, onAccountBusinessID, orderID, domain.PaymentInput{
		OrderID: orderID, PaymentMethod: domain.PaymentMethodOnAccount, AmountPaid: 8.88,
	}); !errors.Is(err, domain.ErrOrderAlreadyPaid) {
		t.Errorf("second charge: err = %v, want ErrOrderAlreadyPaid", err)
	}
}

// A location without a currency charges in the business base currency.
func TestProcessPayment_OnAccountFallsBackToTheBaseCurrency(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := onAccountRepository(db)
	ctx := context.Background()
	cleanOnAccount(t, db)
	t.Cleanup(func() { cleanOnAccount(t, db) })

	f := plantOnAccountFixture(t, db, onAccountBusinessID, "")
	orderID := plantTabOrder(t, db, onAccountBusinessID, f, onAccountCustomerID)
	if err := repo.ProcessPayment(ctx, onAccountBusinessID, orderID, domain.PaymentInput{
		OrderID: orderID, PaymentMethod: domain.PaymentMethodOnAccount, AmountPaid: 8.88,
	}); err != nil {
		t.Fatalf("put on account: %v", err)
	}
	if charge, _ := chargeFact(t, db, onAccountBusinessID, orderID); charge.Currency != "EUR" {
		t.Errorf("charge currency = %q, want the base EUR", charge.Currency)
	}
}

// A location whose currency is NULL has none of its own, so a business whose
// base is LBP is charged in LBP.
func TestProcessPayment_OnAccountTakesTheBaseForANullLocationCurrency(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := onAccountRepository(db)
	ctx := context.Background()
	cleanOnAccount(t, db)
	t.Cleanup(func() { cleanOnAccount(t, db) })

	f := plantOnAccountFixture(t, db, onAccountOtherBusinessID, "")
	if _, err := db.Exec(`UPDATE pos_locations SET currency = NULL WHERE business_id = ? AND id = ?`, onAccountOtherBusinessID, f.locationID); err != nil {
		t.Fatalf("clear the location currency: %v", err)
	}
	orderID := plantTabOrder(t, db, onAccountOtherBusinessID, f, onAccountCustomerID)
	if err := repo.ProcessPayment(ctx, onAccountOtherBusinessID, orderID, domain.PaymentInput{
		OrderID: orderID, PaymentMethod: domain.PaymentMethodOnAccount, AmountPaid: 8.88,
	}); err != nil {
		t.Fatalf("put on account: %v", err)
	}
	if charge, _ := chargeFact(t, db, onAccountOtherBusinessID, orderID); charge.Currency != "LBP" {
		t.Errorf("charge currency = %q, want the base LBP", charge.Currency)
	}
}

// With no customer to owe it, the order stays open and nothing is recorded.
func TestProcessPayment_OnAccountNeedsACustomer(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := onAccountRepository(db)
	ctx := context.Background()
	cleanOnAccount(t, db)
	t.Cleanup(func() { cleanOnAccount(t, db) })

	f := plantOnAccountFixture(t, db, onAccountBusinessID, "USD")
	orderID := plantTabOrder(t, db, onAccountBusinessID, f, 0)
	err := repo.ProcessPayment(ctx, onAccountBusinessID, orderID, domain.PaymentInput{
		OrderID: orderID, PaymentMethod: domain.PaymentMethodOnAccount, AmountPaid: 8.88,
	})
	if !errors.Is(err, domain.ErrOnAccountNeedsCustomer) {
		t.Fatalf("err = %v, want ErrOnAccountNeedsCustomer", err)
	}
	if status, _, _, _ := orderMoney(t, db, onAccountBusinessID, orderID); status != "unpaid" {
		t.Errorf("payment_status = %s, want unpaid", status)
	}
	if _, ok := chargeFact(t, db, onAccountBusinessID, orderID); ok {
		t.Error("a charge fact was recorded for a refused charge")
	}
}

// A cash part contradicts an order paid by nobody, even one small enough that
// a card-led split tender would keep it.
func TestProcessPayment_OnAccountRefusesACashPart(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := onAccountRepository(db)
	ctx := context.Background()
	cleanOnAccount(t, db)
	t.Cleanup(func() { cleanOnAccount(t, db) })

	f := plantOnAccountFixture(t, db, onAccountBusinessID, "USD")
	orderID := plantTabOrder(t, db, onAccountBusinessID, f, onAccountCustomerID)
	two := 2.0
	err := repo.ProcessPayment(ctx, onAccountBusinessID, orderID, domain.PaymentInput{
		OrderID: orderID, PaymentMethod: domain.PaymentMethodOnAccount, AmountPaid: 8.88, CashAmount: &two,
	})
	if !errors.Is(err, domain.ErrCashContradictsMethod) {
		t.Fatalf("err = %v, want ErrCashContradictsMethod", err)
	}
	if status, _, _, _ := orderMoney(t, db, onAccountBusinessID, orderID); status != "unpaid" {
		t.Errorf("payment_status = %s, want unpaid", status)
	}
}

// A fully discounted order owes nothing: it is refused before anything is
// written, so no order is closed with a charge Finance can never invoice.
func TestProcessPayment_OnAccountRefusesAnOrderOwingNothing(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := onAccountRepository(db)
	ctx := context.Background()
	cleanOnAccount(t, db)
	t.Cleanup(func() { cleanOnAccount(t, db) })

	f := plantOnAccountFixture(t, db, onAccountBusinessID, "USD")
	orderID := plantTabOrder(t, db, onAccountBusinessID, f, onAccountCustomerID)
	if _, err := db.Exec(`UPDATE pos_orders SET discount_amount = '9.88', total = '0.00' WHERE business_id = ? AND id = ?`,
		onAccountBusinessID, orderID); err != nil {
		t.Fatalf("discount the order fully: %v", err)
	}
	err := repo.ProcessPayment(ctx, onAccountBusinessID, orderID, domain.PaymentInput{
		OrderID: orderID, PaymentMethod: domain.PaymentMethodOnAccount, AmountPaid: 0.01,
	})
	if !errors.Is(err, domain.ErrOnAccountNothingOwed) {
		t.Fatalf("err = %v, want ErrOnAccountNothingOwed", err)
	}
	if status, _, _, _ := orderMoney(t, db, onAccountBusinessID, orderID); status != "unpaid" {
		t.Errorf("payment_status = %s, want unpaid", status)
	}
	if _, ok := chargeFact(t, db, onAccountBusinessID, orderID); ok {
		t.Error("a charge fact was recorded for an order owing nothing")
	}
}

// No money came in, so the drawer never pays an order on account back.
func TestCreateRefund_RefusesAnOrderOnAccount(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := onAccountRepository(db)
	ctx := context.Background()
	cleanOnAccount(t, db)
	t.Cleanup(func() { cleanOnAccount(t, db) })

	f := plantOnAccountFixture(t, db, onAccountBusinessID, "USD")
	orderID := plantTabOrder(t, db, onAccountBusinessID, f, onAccountCustomerID)
	if err := repo.ProcessPayment(ctx, onAccountBusinessID, orderID, domain.PaymentInput{
		OrderID: orderID, PaymentMethod: domain.PaymentMethodOnAccount, AmountPaid: 8.88,
	}); err != nil {
		t.Fatalf("put on account: %v", err)
	}
	if _, err := repo.CreateRefund(ctx, onAccountBusinessID, orderID, 1, f.sessionID, 8.88, "changed mind"); !errors.Is(err, domain.ErrOnAccountNotRefundable) {
		t.Fatalf("refund err = %v, want ErrOnAccountNotRefundable", err)
	}
	var refunds int
	if err := db.QueryRow(`SELECT COUNT(*) FROM pos_refunds WHERE business_id = ? AND order_id = ?`, onAccountBusinessID, orderID).Scan(&refunds); err != nil {
		t.Fatalf("count refunds: %v", err)
	}
	if refunds != 0 {
		t.Errorf("refunds = %d, want none", refunds)
	}
}

// Another business can neither put the order on account nor read its charge.
func TestProcessPayment_OnAccountStaysInsideTheBusiness(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := onAccountRepository(db)
	ctx := context.Background()
	cleanOnAccount(t, db)
	t.Cleanup(func() { cleanOnAccount(t, db) })

	f := plantOnAccountFixture(t, db, onAccountBusinessID, "USD")
	orderID := plantTabOrder(t, db, onAccountBusinessID, f, onAccountCustomerID)
	err := repo.ProcessPayment(ctx, onAccountOtherBusinessID, orderID, domain.PaymentInput{
		OrderID: orderID, PaymentMethod: domain.PaymentMethodOnAccount, AmountPaid: 8.88,
	})
	if !errors.Is(err, domain.ErrOrderNotFound) {
		t.Fatalf("foreign charge err = %v, want ErrOrderNotFound", err)
	}
	if _, err := repo.GetOrderCharge(ctx, onAccountOtherBusinessID, orderID); !errors.Is(err, domain.ErrOrderNotFound) {
		t.Errorf("foreign charge read err = %v, want ErrOrderNotFound", err)
	}
	if status, _, _, _ := orderMoney(t, db, onAccountBusinessID, orderID); status != "unpaid" {
		t.Errorf("payment_status = %s, want unpaid", status)
	}
}

// An order's History lines say what its amounts are in: its location's
// currency, else its own business's base, and never another business's order.
func TestOrderCurrency_LocationThenTheBusinessBase(t *testing.T) {
	db := testutil.OpenDB(t)
	cleanOnAccount(t, db)
	t.Cleanup(func() { cleanOnAccount(t, db) })
	repo := onAccountRepository(db)
	ctx := context.Background()

	withCurrency := plantTabOrder(t, db, onAccountBusinessID, plantOnAccountFixture(t, db, onAccountBusinessID, "usd"), onAccountCustomerID)
	withoutCurrency := plantTabOrder(t, db, onAccountOtherBusinessID, plantOnAccountFixture(t, db, onAccountOtherBusinessID, ""), 0)

	if got, err := repo.OrderCurrency(ctx, onAccountBusinessID, withCurrency); err != nil || got != "USD" {
		t.Fatalf("location currency = %q, %v; want USD", got, err)
	}
	if got, err := repo.OrderCurrency(ctx, onAccountOtherBusinessID, withoutCurrency); err != nil || got != "LBP" {
		t.Fatalf("no location currency = %q, %v; want the business base LBP", got, err)
	}
	if _, err := repo.OrderCurrency(ctx, onAccountBusinessID, withoutCurrency); !errors.Is(err, domain.ErrOrderNotFound) {
		t.Fatalf("another business's order: err = %v, want not found", err)
	}
}
