package infrastructure

import (
	"context"
	"database/sql"
	"errors"

	"github.com/voxire/onion/internal/modules/pos/orders/internal/domain"
	"github.com/voxire/onion/internal/platform/logger"
)

// OrderTill reads where an order was taken. Scoped to the business, so
// another business's order is not found.
func (r *Repository) OrderTill(ctx context.Context, businessID, orderID int64) (domain.OrderTill, error) {
	var till domain.OrderTill
	var location, session, staff sql.NullInt64
	err := r.pool.QueryRowContext(ctx, `
		SELECT o.location_id, o.session_id, o.staff_id, UPPER(TRIM(COALESCE(l.currency, '')))
		FROM pos_orders o
		LEFT JOIN pos_locations l ON l.id = o.location_id AND l.business_id = o.business_id
		WHERE o.business_id = ? AND o.id = ?`, businessID, orderID).Scan(&location, &session, &staff, &till.LocationCurrency)
	if errors.Is(err, sql.ErrNoRows) {
		return domain.OrderTill{}, domain.ErrOrderNotFound
	}
	if err != nil {
		logger.Ctx(ctx).Error("Failed to read the order's till", logger.Error(err))
		return domain.OrderTill{}, err
	}
	till.LocationID = location.Int64
	if session.Valid {
		till.SessionID = &session.Int64
	}
	if staff.Valid {
		till.StaffID = &staff.Int64
	}
	return till, nil
}

// insertSaleCashLines stores a sale's cash lines in the payment's
// transaction, with the session the order belongs to, so its drawer counts
// them per currency.
func insertSaleCashLines(ctx context.Context, tx *sql.Tx, businessID, orderID int64, sessionID sql.NullInt64, cash *domain.SaleCash) error {
	var orderServerRate, orderFlag sql.NullString
	if cash.OrderServerRate != "" {
		orderServerRate = sql.NullString{String: cash.OrderServerRate, Valid: true}
	}
	if cash.OrderRateFlag != "" {
		orderFlag = sql.NullString{String: cash.OrderRateFlag, Valid: true}
	}
	for _, line := range cash.Lines {
		var serverRate, flag sql.NullString
		if line.ServerExchangeRate != "" {
			serverRate = sql.NullString{String: line.ServerExchangeRate, Valid: true}
		}
		if line.RateFlag != "" {
			flag = sql.NullString{String: line.RateFlag, Valid: true}
		}
		if line.BaseAmount == nil {
			return errors.New("pos orders: a sale cash line has no base amount")
		}
		if _, err := tx.ExecContext(ctx, `
			INSERT INTO pos_order_cash_lines
				(business_id, order_id, session_id, direction, currency, amount, exchange_rate, server_exchange_rate, rate_flag, base_amount,
				 order_currency, order_exchange_rate, order_server_exchange_rate, order_rate_flag)
			VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
			businessID, orderID, sessionID, line.Direction, line.Currency, line.Amount.String(),
			line.ExchangeRate, serverRate, flag, line.BaseAmount.String(),
			cash.OrderCurrency.Code, cash.OrderRate, orderServerRate, orderFlag); err != nil {
			logger.Ctx(ctx).Error("Failed to store a sale cash line", logger.Error(err))
			return err
		}
	}
	return nil
}
