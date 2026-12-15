package pos

import "context"

// OrderChargedToAccountType is the fact a POS order put on a customer's
// account publishes. Finance turns it into an invoice for that customer, at
// most once per order.
const OrderChargedToAccountType = "pos_order_charged_to_account"

// ChargedOrder is a POS order put on a customer's account, with the amounts
// the till charged. Amounts are decimal strings in Currency, exactly as the
// order stored them.
type ChargedOrder struct {
	CustomerID     int64              `json:"customer_id"`
	LocationID     int64              `json:"location_id"`
	OrderNumber    string             `json:"order_number"`
	Currency       string             `json:"currency"`
	ChargedOn      string             `json:"charged_on"`
	Subtotal       string             `json:"subtotal"`
	DiscountAmount string             `json:"discount_amount"`
	TaxAmount      string             `json:"tax_amount"`
	Total          string             `json:"total"`
	Lines          []ChargedOrderLine `json:"lines"`
}

// ChargedOrderLine is one line of a charged order.
type ChargedOrderLine struct {
	Description string `json:"description"`
	Quantity    string `json:"quantity"`
	UnitPrice   string `json:"unit_price"`
	Total       string `json:"total"`
}

// AccountCharger records what a customer owes for a POS order. Finance
// implements it; it must be idempotent per order, because the POS calls it
// right after the sale and the fact above delivers the same charge again.
type AccountCharger interface {
	ChargePOSOrder(ctx context.Context, businessID, orderID int64, charge ChargedOrder) error
}
