package infrastructure

import (
	"context"
	"database/sql"
	"errors"
	"fmt"

	"github.com/voxire/onion/internal/modules/pos/references"
	"github.com/voxire/onion/internal/modules/pos/sessions/internal/domain"
	"github.com/voxire/onion/internal/modules/pos/sessions/internal/infrastructure/persistence/sqlc"
	"github.com/voxire/onion/internal/platform/currency"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/money"
	"github.com/voxire/onion/internal/platform/sqlutil"
)

// BaseCurrencyReader returns a business's base currency. Organization owns it,
// so POS takes it injected instead of reading the businesses table.
type BaseCurrencyReader func(ctx context.Context, businessID int64) (string, error)

type Repository struct {
	queries      *sqlc.Queries
	pool         *sql.DB
	refs         *references.Reader
	baseCurrency BaseCurrencyReader
}

func NewRepository(db *sql.DB, baseCurrency BaseCurrencyReader) *Repository {
	pool := db
	return &Repository{
		queries:      sqlc.New(pool),
		pool:         pool,
		refs:         references.NewReader(pool),
		baseCurrency: baseCurrency,
	}
}

func (r *Repository) List(ctx context.Context, businessID int64) ([]domain.Session, error) {
	rows, err := r.queries.ListSessionsByOwner(ctx, businessID)
	if err != nil {
		logger.Ctx(ctx).Error("Failed to list sessions", logger.Error(err))
		return nil, err
	}

	sessions := make([]domain.Session, 0, len(rows))
	for _, row := range rows {
		s := domain.Session{
			ID:           row.ID,
			OwnerID:      row.OwnerID,
			BusinessID:   row.BusinessID,
			OpeningFloat: sqlutil.DecimalToFloat(row.OpeningCash.String),
			ClosingFloat: sqlutil.DecimalToFloat(row.ClosingCash.String),
			TotalSales:   sqlutil.DecimalToFloat(row.TotalSales.String),
			Status:       string(row.Status.PosSessionsStatus),
			OpenedAt:     row.OpenedAt.Time,
			CreatedAt:    row.OpenedAt.Time,
		}
		if row.LocationID.Valid {
			s.LocationID = &row.LocationID.Int64
		}
		if row.StaffID != 0 {
			s.StaffID = &row.StaffID
		}
		if row.ClosedAt.Valid {
			t := row.ClosedAt.Time
			s.ClosedAt = &t
		}
		sessions = append(sessions, s)
	}
	return sessions, nil
}

func (r *Repository) Get(ctx context.Context, businessID, id int64) (*domain.Session, error) {
	row, err := r.queries.GetSessionByID(ctx, sqlc.GetSessionByIDParams{ID: id, BusinessID: businessID})
	if err != nil {
		if errors.Is(err, sql.ErrNoRows) {
			return nil, domain.ErrSessionNotFound
		}
		logger.Ctx(ctx).Error("Failed to get session", logger.Error(err))
		return nil, err
	}
	s := domain.Session{
		ID:           row.ID,
		OwnerID:      row.OwnerID,
		BusinessID:   row.BusinessID,
		OpeningFloat: sqlutil.DecimalToFloat(row.OpeningCash.String),
		ClosingFloat: sqlutil.DecimalToFloat(row.ClosingCash.String),
		TotalSales:   sqlutil.DecimalToFloat(row.TotalSales.String),
		Status:       string(row.Status.PosSessionsStatus),
		OpenedAt:     row.OpenedAt.Time,
		CreatedAt:    row.OpenedAt.Time,
	}
	if row.LocationID.Valid {
		s.LocationID = &row.LocationID.Int64
	}
	if row.StaffID != 0 {
		s.StaffID = &row.StaffID
	}
	if row.ClosedAt.Valid {
		t := row.ClosedAt.Time
		s.ClosedAt = &t
	}
	return &s, nil
}

func (r *Repository) Open(ctx context.Context, input domain.OpenSessionInput) (int64, error) {
	if input.LocationID != nil && *input.LocationID > 0 {
		ok, err := r.refs.LocationExists(ctx, input.BusinessID, *input.LocationID)
		if err != nil {
			return 0, err
		}
		if !ok {
			return 0, domain.ErrLocationNotFound
		}
	}
	var staffID int64
	if input.StaffID != nil {
		staffID = *input.StaffID
	}

	tx, err := r.pool.BeginTx(ctx, &sql.TxOptions{Isolation: sql.LevelSerializable})
	if err != nil {
		return 0, err
	}
	defer tx.Rollback()

	lockName := fmt.Sprintf("pos_session:%d:%d", input.BusinessID, staffID)
	var acquired int
	if err := tx.QueryRowContext(ctx, `SELECT GET_LOCK(?, 5)`, lockName).Scan(&acquired); err != nil {
		return 0, err
	}
	if acquired != 1 {
		return 0, fmt.Errorf("session is already being opened")
	}
	// MySQL named locks are connection-scoped: COMMIT/ROLLBACK do not release
	// them, and database/sql refuses to run statements on a finished Tx, so a
	// deferred RELEASE_LOCK after Commit never reaches the server and leaks
	// the lock onto the pooled connection. Keep a deferred best-effort release
	// for the early-return paths and release explicitly (with the result
	// checked) while the transaction is still open on the success path below.
	defer func() {
		_ = releaseNamedLock(ctx, tx, lockName)
	}()

	var exists int
	if err := tx.QueryRowContext(ctx, `SELECT EXISTS(
		SELECT 1 FROM pos_sessions WHERE business_id = ? AND staff_id = ? AND status = 'open')`, input.BusinessID, staffID).Scan(&exists); err != nil {
		return 0, err
	}
	if exists == 1 {
		return 0, domain.ErrSessionAlreadyOpen
	}

	var locationID any
	if input.LocationID != nil {
		locationID = *input.LocationID
	}
	result, err := tx.ExecContext(ctx, `
		INSERT INTO pos_sessions (owner_id, business_id, location_id, staff_id, opening_cash, status, opened_at)
		VALUES (?, ?, ?, ?, ?, 'open', NOW())`, input.OwnerID, input.BusinessID, locationID, staffID, sqlutil.FloatToDecimal(input.OpeningFloat))
	if err != nil {
		logger.Ctx(ctx).Error("Failed to open session", logger.Error(err))
		return 0, err
	}
	id, err := result.LastInsertId()
	if err != nil {
		return 0, err
	}
	if err := releaseNamedLock(ctx, tx, lockName); err != nil {
		logger.Ctx(ctx).Error("Failed to release session lock", logger.Error(err))
		return 0, err
	}
	if err := tx.Commit(); err != nil {
		return 0, err
	}
	return id, nil
}

// releaseNamedLock releases a MySQL named lock held by tx. It must be called
// while tx is still open: MySQL releases named locks at connection close, not
// at COMMIT/ROLLBACK, and a finished *sql.Tx returns ErrTxDone without sending
// the statement, which would leak the lock on the pooled connection.
func releaseNamedLock(ctx context.Context, tx *sql.Tx, name string) error {
	var released sql.NullInt64
	if err := tx.QueryRowContext(ctx, `SELECT RELEASE_LOCK(?)`, name).Scan(&released); err != nil {
		return err
	}
	if !released.Valid || released.Int64 != 1 {
		return fmt.Errorf("mysql lock %q was not held by this connection", name)
	}
	return nil
}

// Close closes an open session and stores what was counted in each of its
// currencies, in one transaction: a close is either fully recorded or not at
// all.
func (r *Repository) Close(ctx context.Context, input domain.CloseSessionInput) error {
	businessID := input.BusinessID
	if businessID == 0 {
		businessID = input.OwnerID
	}

	// The session row keeps its figures in cents; the exact count, three
	// decimals for a dinar session, is the close count stored below.
	counted, err := currency.AmountFromFloat64(input.ClosingFloat)
	if err != nil {
		return err
	}
	closing := toCents(counted)
	difference := closing - input.ExpectedCash

	tx, err := r.pool.BeginTx(ctx, nil)
	if err != nil {
		return err
	}
	defer func() { _ = tx.Rollback() }()

	var result sql.Result
	if input.StaffID != 0 {
		result, err = tx.ExecContext(ctx, `
			UPDATE pos_sessions SET closing_cash = ?, expected_cash = ?, cash_difference = ?,
				status = 'closed', closed_at = NOW()
			WHERE id = ? AND business_id = ? AND staff_id = ? AND status = 'open'`,
			closing.String(), input.ExpectedCash.String(), difference.String(),
			input.ID, businessID, input.StaffID)
	} else {
		result, err = r.queries.WithTx(tx).CloseSession(ctx, sqlc.CloseSessionParams{
			ClosingCash:    sql.NullString{String: closing.String(), Valid: true},
			ExpectedCash:   sql.NullString{String: input.ExpectedCash.String(), Valid: true},
			CashDifference: sql.NullString{String: difference.String(), Valid: true},
			ID:             input.ID,
			BusinessID:     businessID,
		})
	}
	if err != nil {
		logger.Ctx(ctx).Error("Failed to close session", logger.Error(err))
		return err
	}
	rows, err := result.RowsAffected()
	if err != nil {
		return err
	}
	if rows == 0 {
		return domain.ErrSessionNotFound
	}
	for _, count := range input.CloseCounts {
		var counted, diff sql.NullString
		if count.Counted != nil {
			counted = sql.NullString{String: count.Counted.String(), Valid: true}
		}
		if count.Difference != nil {
			diff = sql.NullString{String: count.Difference.String(), Valid: true}
		}
		if _, err := tx.ExecContext(ctx, `
			INSERT INTO pos_session_close_counts (business_id, session_id, currency, expected, counted, difference)
			VALUES (?, ?, ?, ?, ?, ?)`,
			businessID, input.ID, count.Currency, count.Expected.String(), counted, diff); err != nil {
			logger.Ctx(ctx).Error("Failed to store session close count", logger.Error(err))
			return err
		}
	}
	return tx.Commit()
}

// CloseCounts reads the per-currency counts stored when a session was closed,
// the session's own currency first. A staff caller reads only a session they
// opened; a session closed before counts were stored has none.
func (r *Repository) CloseCounts(ctx context.Context, businessID, sessionID, staffID int64) ([]domain.CloseCount, error) {
	rows, err := r.pool.QueryContext(ctx, `
		SELECT c.currency, c.expected, c.counted, c.difference
		FROM pos_session_close_counts c
		JOIN pos_sessions s ON s.id = c.session_id AND s.business_id = c.business_id
		WHERE c.business_id = ? AND c.session_id = ? AND s.status = 'closed'
		  AND (? = 0 OR s.staff_id = ?)
		ORDER BY c.id
		LIMIT 50`, businessID, sessionID, staffID, staffID)
	if err != nil {
		logger.Ctx(ctx).Error("Failed to read session close counts", logger.Error(err))
		return nil, err
	}
	defer rows.Close()
	var counts []domain.CloseCount
	for rows.Next() {
		var code string
		var expected currency.Amount
		var counted, diff sql.NullString
		if err := rows.Scan(&code, &expected, &counted, &diff); err != nil {
			logger.Ctx(ctx).Error("Failed to read session close count", logger.Error(err))
			return nil, err
		}
		count := domain.CloseCount{Currency: code, MinorUnits: domain.MinorUnits(code), Expected: expected}
		if counted.Valid {
			value, err := currency.ParseAmount(counted.String)
			if err != nil {
				return nil, err
			}
			count.Counted = &value
		}
		if diff.Valid {
			value, err := currency.ParseAmount(diff.String)
			if err != nil {
				return nil, err
			}
			count.Difference = &value
		}
		counts = append(counts, count)
	}
	if err := rows.Err(); err != nil {
		logger.Ctx(ctx).Error("Failed to read session close counts", logger.Error(err))
		return nil, err
	}
	return counts, nil
}

// SessionCash totals the cash one session handled. Every query is scoped to
// the business and the session, so another register's sales never reach this
// drawer and a session that crossed midnight keeps everything it took.
func (r *Repository) SessionCash(ctx context.Context, businessID, sessionID int64) (domain.SessionCash, error) {
	var cash domain.SessionCash
	var locationCurrency string
	err := r.pool.QueryRowContext(ctx, `
		SELECT COALESCE(s.opening_cash, 0), UPPER(TRIM(COALESCE(l.currency, '')))
		FROM pos_sessions s
		LEFT JOIN pos_locations l ON l.id = s.location_id AND l.business_id = s.business_id
		WHERE s.id = ? AND s.business_id = ?`, sessionID, businessID).Scan(&cash.OpeningFloat, &locationCurrency)
	if errors.Is(err, sql.ErrNoRows) {
		return domain.SessionCash{}, domain.ErrSessionNotFound
	}
	if err != nil {
		logger.Ctx(ctx).Error("Failed to read session opening float", logger.Error(err))
		return domain.SessionCash{}, err
	}
	cash.Currency, err = r.sessionCurrency(ctx, businessID, locationCurrency)
	if err != nil {
		return domain.SessionCash{}, err
	}

	// Refunded orders stay in: the cash came in, and its refund is taken off
	// below. Leaving them out would take a full refund off twice.
	//
	// cash_amount is the cash part of the payment, so a split tender adds only
	// its cash share. An order paid before that column existed has none, and
	// falls back to its one payment method: all of its total if cash, else none.
	//
	// A sale taken in more than one currency counts through its cash lines
	// instead (addSaleCashLines), which say what really went into the drawer
	// in each currency, so its cash_amount is left out here.
	err = r.pool.QueryRowContext(ctx, `
		SELECT COALESCE(SUM(COALESCE(o.cash_amount, CASE WHEN o.payment_method = 'cash' THEN o.total ELSE 0 END)), 0)
		FROM pos_orders o
		WHERE o.business_id = ? AND o.session_id = ?
		  AND o.payment_status IN ('paid', 'refunded')
		  AND NOT EXISTS (
			SELECT 1 FROM pos_order_cash_lines c
			WHERE c.business_id = o.business_id AND c.order_id = o.id
		  )`, businessID, sessionID).Scan(&cash.CashSales)
	if err != nil {
		logger.Ctx(ctx).Error("Failed to total session cash sales", logger.Error(err))
		return domain.SessionCash{}, err
	}

	// Refunds carry no payment method, so the order's method decides: a card
	// order's refund goes back to the card, not out of the drawer.
	//
	// A refund comes out of the drawer that paid it, which is not always the
	// one that took the sale: refunding yesterday's sale at another register
	// today. A refund recorded before pos_refunds.session_id existed has none
	// and stays with its order's session, as it always did.
	err = r.pool.QueryRowContext(ctx, `
		SELECT COALESCE(SUM(r.amount), 0)
		FROM pos_refunds r
		JOIN pos_orders o ON o.id = r.order_id AND o.business_id = r.business_id
		WHERE r.business_id = ? AND COALESCE(r.session_id, o.session_id) = ? AND o.payment_method = 'cash'`,
		businessID, sessionID).Scan(&cash.CashRefunds)
	if err != nil {
		logger.Ctx(ctx).Error("Failed to total session cash refunds", logger.Error(err))
		return domain.SessionCash{}, err
	}

	if err := r.addDrawerMovements(ctx, businessID, sessionID, &cash); err != nil {
		return domain.SessionCash{}, err
	}
	if err := r.addSaleCashLines(ctx, businessID, sessionID, &cash); err != nil {
		return domain.SessionCash{}, err
	}
	return cash, nil
}

// addSaleCashLines adds the cash of sales taken in more than one currency,
// per currency: what customers handed over less the change given back. The
// session's own currency joins its cash sales, in cents; every other one
// joins that currency's cash in and out, beside the Register entries. Only
// paid and refunded sales count, as for cash_amount.
func (r *Repository) addSaleCashLines(ctx context.Context, businessID, sessionID int64, cash *domain.SessionCash) error {
	rows, err := r.pool.QueryContext(ctx, `
		SELECT UPPER(TRIM(c.currency)),
			COALESCE(SUM(CASE WHEN c.direction = 'tendered' THEN c.amount ELSE 0 END), 0),
			COALESCE(SUM(CASE WHEN c.direction = 'change' THEN c.amount ELSE 0 END), 0)
		FROM pos_order_cash_lines c
		JOIN pos_orders o ON o.id = c.order_id AND o.business_id = c.business_id
		WHERE c.business_id = ? AND o.session_id = ?
		  AND o.payment_status IN ('paid', 'refunded')
		GROUP BY UPPER(TRIM(c.currency))
		ORDER BY UPPER(TRIM(c.currency))
		LIMIT 50`, businessID, sessionID)
	if err != nil {
		logger.Ctx(ctx).Error("Failed to total session sale cash lines", logger.Error(err))
		return err
	}
	defer rows.Close()
	for rows.Next() {
		var code string
		var in, out currency.Amount
		if err := rows.Scan(&code, &in, &out); err != nil {
			logger.Ctx(ctx).Error("Failed to read session sale cash lines", logger.Error(err))
			return err
		}
		if code == cash.Currency {
			// The session's own currency is counted in cents, as its opening
			// float, cash sales, refunds and swaps are. The lines are summed
			// first and rounded once, so a three decimal currency is off by
			// at most half of its last decimal per session, never per sale.
			cash.CashSales += toCents(in - out)
			continue
		}
		cash.AddOther(code, in, out)
	}
	if err := rows.Err(); err != nil {
		logger.Ctx(ctx).Error("Failed to read session sale cash lines", logger.Error(err))
		return err
	}
	return nil
}

// toCents rounds an entry total to cents, half away from zero, to add it to
// the session's sales, which are kept in cents. Only a session whose own
// currency takes three decimals loses anything, and orders in such a currency
// are already rounded to cents.
func toCents(amount currency.Amount) money.Amount {
	thousandths := int64(amount)
	if thousandths < 0 {
		return money.Amount(-((-thousandths + 5) / 10))
	}
	return money.Amount((thousandths + 5) / 10)
}

// sessionCurrency is the location's currency, otherwise the business base
// currency: the same rule Register entries use, so they always agree.
func (r *Repository) sessionCurrency(ctx context.Context, businessID int64, locationCurrency string) (string, error) {
	if locationCurrency != "" {
		return locationCurrency, nil
	}
	if r.baseCurrency == nil {
		return "", errors.New("pos sessions: base currency reader is not configured")
	}
	currency, err := r.baseCurrency(ctx, businessID)
	if errors.Is(err, sql.ErrNoRows) {
		return "", domain.ErrSessionNotFound
	}
	if err != nil {
		logger.Ctx(ctx).Error("Failed to read business base currency", logger.Error(err))
		return "", err
	}
	return currency, nil
}

// addDrawerMovements totals the Register entries that moved cash into or out
// of this session's drawer, per currency, by place rather than by type. A
// currency swap's legs come from or go to the exchange, and are kept apart
// from paid ins and paid outs.
func (r *Repository) addDrawerMovements(ctx context.Context, businessID, sessionID int64, cash *domain.SessionCash) error {
	rows, err := r.pool.QueryContext(ctx, `
		SELECT UPPER(TRIM(currency)),
			COALESCE(SUM(CASE WHEN from_place = 'drawer' AND from_place_id = ? AND to_place = 'safe' THEN amount ELSE 0 END), 0),
			COALESCE(SUM(CASE WHEN to_place = 'drawer' AND to_place_id = ? AND from_place <> 'exchange' THEN amount ELSE 0 END), 0),
			COALESCE(SUM(CASE WHEN from_place = 'drawer' AND from_place_id = ? AND to_place NOT IN ('safe', 'exchange') THEN amount ELSE 0 END), 0),
			COALESCE(SUM(CASE WHEN from_place = 'exchange' AND to_place = 'drawer' AND to_place_id = ? THEN amount ELSE 0 END), 0),
			COALESCE(SUM(CASE WHEN from_place = 'drawer' AND from_place_id = ? AND to_place = 'exchange' THEN amount ELSE 0 END), 0)
		FROM pos_cash_movements
		WHERE business_id = ? AND session_id = ?
		GROUP BY UPPER(TRIM(currency))
		ORDER BY UPPER(TRIM(currency))
		LIMIT 50`, sessionID, sessionID, sessionID, sessionID, sessionID, businessID, sessionID)
	if err != nil {
		logger.Ctx(ctx).Error("Failed to total session cash movements", logger.Error(err))
		return err
	}
	defer rows.Close()
	for rows.Next() {
		var code string
		var drops, ins, outs, swapsIn, swapsOut currency.Amount
		if err := rows.Scan(&code, &drops, &ins, &outs, &swapsIn, &swapsOut); err != nil {
			logger.Ctx(ctx).Error("Failed to read session cash movements", logger.Error(err))
			return err
		}
		if code == cash.Currency {
			// The session's own currency is counted with its sales, which
			// are in cents.
			cash.Drops, cash.PaidIns, cash.PaidOuts = toCents(drops), toCents(ins), toCents(outs)
			cash.SwapsIn, cash.SwapsOut = toCents(swapsIn), toCents(swapsOut)
			continue
		}
		cash.OtherCurrencies = append(cash.OtherCurrencies, domain.CurrencyCash{Currency: code, In: ins + swapsIn, Out: drops + outs + swapsOut})
	}
	if err := rows.Err(); err != nil {
		logger.Ctx(ctx).Error("Failed to read session cash movements", logger.Error(err))
		return err
	}
	return nil
}
