package infrastructure

import (
	"context"
	"database/sql"
	"errors"
	"strings"
	"time"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/pos/internal/outbox"
	"github.com/voxire/onion/internal/modules/pos/orders/internal/domain"
	sqlc "github.com/voxire/onion/internal/modules/pos/orders/internal/infrastructure/persistence/sqlc"
	"github.com/voxire/onion/internal/platform/eventbus"
)

// WithBaseCurrencyReader supplies the business base currency, which an order
// on account is charged in when its location has no currency of its own.
// Organization owns it, so POS takes it injected.
func (r *Repository) WithBaseCurrencyReader(read func(context.Context, int64) (string, error)) *Repository {
	r.baseCurrency = read
	return r
}

// GetOrderCharge is what the customer owes for an order put on their account.
func (r *Repository) GetOrderCharge(ctx context.Context, businessID, orderID int64) (poscontract.ChargedOrder, error) {
	return r.orderCharge(ctx, r.queries, businessID, orderID)
}

func (r *Repository) orderCharge(ctx context.Context, q *sqlc.Queries, businessID, orderID int64) (poscontract.ChargedOrder, error) {
	row, err := q.GetOrderCharge(ctx, sqlc.GetOrderChargeParams{BusinessID: businessID, ID: orderID})
	if errors.Is(err, sql.ErrNoRows) {
		return poscontract.ChargedOrder{}, domain.ErrOrderNotFound
	}
	if err != nil {
		return poscontract.ChargedOrder{}, err
	}
	if !row.CustomerID.Valid || row.CustomerID.Int64 <= 0 {
		return poscontract.ChargedOrder{}, domain.ErrOnAccountNeedsCustomer
	}
	// The query reads a NULL location currency as empty, so NULL, empty and
	// blank are all unset and the business base is taken.
	currency := strings.ToUpper(strings.TrimSpace(row.LocationCurrency))
	if currency == "" {
		if r.baseCurrency == nil {
			return poscontract.ChargedOrder{}, errors.New("pos orders: base currency reader is not configured")
		}
		if currency, err = r.baseCurrency(ctx, businessID); err != nil {
			return poscontract.ChargedOrder{}, err
		}
	}
	chargedOn := time.Now().UTC()
	if row.PaidAt.Valid {
		chargedOn = row.PaidAt.Time.UTC()
	}
	lines, err := q.ListOrderChargeLines(ctx, sqlc.ListOrderChargeLinesParams{BusinessID: businessID, OrderID: orderID})
	if err != nil {
		return poscontract.ChargedOrder{}, err
	}
	charge := poscontract.ChargedOrder{
		CustomerID:     row.CustomerID.Int64,
		LocationID:     row.LocationID.Int64,
		OrderNumber:    row.OrderNumber,
		Currency:       currency,
		ChargedOn:      chargedOn.Format(time.DateOnly),
		Subtotal:       row.Subtotal.String,
		DiscountAmount: row.DiscountAmount.String,
		TaxAmount:      row.TaxAmount.String,
		Total:          row.Total.String,
		Lines:          make([]poscontract.ChargedOrderLine, 0, len(lines)),
	}
	for _, line := range lines {
		description := line.Name
		if variant := strings.TrimSpace(line.VariantName.String); variant != "" {
			description += " (" + variant + ")"
		}
		charge.Lines = append(charge.Lines, poscontract.ChargedOrderLine{
			Description: description,
			Quantity:    line.Quantity,
			UnitPrice:   line.UnitPrice,
			Total:       line.Total,
		})
	}
	return charge, nil
}

// publishOrderCharged records, with the sale, that Finance must invoice the
// customer for it. The POS also charges right after the sale; this fact is
// what guarantees the invoice when that call fails.
func (r *Repository) publishOrderCharged(ctx context.Context, tx *sql.Tx, businessID, orderID int64) error {
	charge, err := r.orderCharge(ctx, r.queries.WithTx(tx), businessID, orderID)
	if err != nil {
		return err
	}
	return outbox.Publish(ctx, tx, eventbus.Event{
		BusinessID: businessID, Type: poscontract.OrderChargedToAccountType,
		SubjectType: "pos_order", SubjectID: orderID, Payload: charge,
	})
}

// OrderCurrency is what an order's amounts are in: its location's currency,
// else the business base, by the same rule as a charge to an account.
func (r *Repository) OrderCurrency(ctx context.Context, businessID, orderID int64) (string, error) {
	row, err := r.queries.GetOrderCharge(ctx, sqlc.GetOrderChargeParams{BusinessID: businessID, ID: orderID})
	if errors.Is(err, sql.ErrNoRows) {
		return "", domain.ErrOrderNotFound
	}
	if err != nil {
		return "", err
	}
	if currency := strings.ToUpper(strings.TrimSpace(row.LocationCurrency)); currency != "" {
		return currency, nil
	}
	if r.baseCurrency == nil {
		return "", errors.New("pos orders: base currency reader is not configured")
	}
	return r.baseCurrency(ctx, businessID)
}
