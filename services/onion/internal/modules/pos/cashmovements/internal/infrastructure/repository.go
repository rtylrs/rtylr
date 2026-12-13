package infrastructure

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"strings"

	"github.com/go-sql-driver/mysql"

	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/domain"
	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/infrastructure/persistence/sqlc"
	"github.com/voxire/onion/internal/modules/pos/references"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/money"
	"github.com/voxire/onion/internal/platform/sqlutil"
)

const mysqlErrDuplicateEntry = 1062

// BaseCurrencyReader returns a business's base currency. Organization owns
// it; an unknown or inactive business returns sql.ErrNoRows.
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

func (r *Repository) ListBySession(ctx context.Context, businessID, sessionID int64) ([]domain.CashMovement, error) {
	rows, err := r.queries.ListCashMovementsBySession(ctx, sqlc.ListCashMovementsBySessionParams{
		BusinessID: businessID,
		SessionID:  sessionID,
	})
	if err != nil {
		logger.Ctx(ctx).Error("Failed to list cash movements", logger.Error(err))
		return nil, err
	}

	movements := make([]domain.CashMovement, 0, len(rows))
	for _, row := range rows {
		m, err := toDomain(row)
		if err != nil {
			logger.Ctx(ctx).Error("Failed to read cash movement", logger.Error(err))
			return nil, err
		}
		movements = append(movements, m)
	}
	return movements, nil
}

func (r *Repository) Get(ctx context.Context, businessID, id int64) (domain.CashMovement, error) {
	row, err := r.queries.GetCashMovement(ctx, sqlc.GetCashMovementParams{BusinessID: businessID, ID: id})
	if err != nil {
		return domain.CashMovement{}, err
	}
	return toDomain(row)
}

func (r *Repository) GetByClientEntryID(ctx context.Context, businessID int64, clientEntryID string) (domain.CashMovement, error) {
	row, err := r.queries.GetCashMovementByClientEntryID(ctx, sqlc.GetCashMovementByClientEntryIDParams{
		BusinessID:    businessID,
		ClientEntryID: sql.NullString{String: clientEntryID, Valid: true},
	})
	if err != nil {
		return domain.CashMovement{}, err
	}
	return toDomain(row)
}

func (r *Repository) Create(ctx context.Context, input domain.CreateCashMovementInput) (int64, error) {
	locationCurrency, err := r.queries.GetLocationCurrency(ctx, sqlc.GetLocationCurrencyParams{BusinessID: input.BusinessID, ID: input.BranchID})
	if errors.Is(err, sql.ErrNoRows) {
		return 0, domain.ErrLocationNotFound
	}
	if err != nil {
		return 0, err
	}
	if r.baseCurrency == nil {
		return 0, errors.New("cash movements: base currency reader not configured")
	}
	baseCurrency, err := r.baseCurrency(ctx, input.BusinessID)
	if errors.Is(err, sql.ErrNoRows) {
		return 0, domain.ErrLocationNotFound
	}
	if err != nil {
		return 0, err
	}
	if input.TerminalID != nil && *input.TerminalID > 0 {
		ok, err := r.refs.TerminalExists(ctx, input.BusinessID, *input.TerminalID)
		if err != nil {
			return 0, err
		}
		if !ok {
			return 0, domain.ErrTerminalNotFound
		}
	}
	// The session must be open, opened by the account sending the entry, and
	// at this location: the location decides which safe a drop goes to. The
	// device account opens the session and every employee who signs in with
	// their PIN records into the same drawer, so it is the sender, not the
	// employee, that has to match.
	var sessionOK int
	if err := r.pool.QueryRowContext(ctx, `SELECT EXISTS(
		SELECT 1 FROM pos_sessions
		WHERE id = ? AND business_id = ? AND staff_id = ? AND status = 'open'
		  AND (location_id IS NULL OR location_id = ?))`,
		input.SessionID, input.BusinessID, input.RecordedByUserID, input.BranchID).Scan(&sessionOK); err != nil {
		return 0, err
	}
	if sessionOK != 1 {
		return 0, domain.ErrSessionNotFound
	}

	locationCurrency = strings.ToUpper(strings.TrimSpace(locationCurrency))
	baseCurrency = strings.ToUpper(strings.TrimSpace(baseCurrency))
	if baseCurrency == "" {
		baseCurrency = "USD"
	}
	if locationCurrency == "" {
		locationCurrency = baseCurrency
	}
	if input.Currency != "" && input.Currency != locationCurrency {
		return 0, domain.ErrCurrencyNotAccepted
	}
	// Until rates are recorded, only an entry already in the base currency has
	// a known base amount; any other keeps the rate and base amount unknown.
	var rate, baseAmount sql.NullString
	if locationCurrency == baseCurrency {
		rate = sql.NullString{String: "1", Valid: true}
		baseAmount = sql.NullString{String: input.Amount.String(), Valid: true}
	}

	from, to, err := domain.ResolvePlaces(input.Type, input.Source, input.SessionID, input.BranchID)
	if err != nil {
		return 0, fmt.Errorf("%w: %v", domain.ErrInvalidEntry, err)
	}

	var clientEntryID sql.NullString
	if input.ClientEntryID != nil {
		clientEntryID = sql.NullString{String: strings.TrimSpace(*input.ClientEntryID), Valid: true}
	}
	var occurredAt sql.NullTime
	if input.OccurredAt != nil {
		occurredAt = sql.NullTime{Time: input.OccurredAt.UTC(), Valid: true}
	}

	result, err := r.queries.CreateCashMovement(ctx, sqlc.CreateCashMovementParams{
		BusinessID:       input.BusinessID,
		BranchID:         input.BranchID,
		TerminalID:       nullInt64Ptr(input.TerminalID),
		SessionID:        input.SessionID,
		EmployeeID:       input.EmployeeID,
		RecordedByUserID: sqlutil.NullInt64(input.RecordedByUserID),
		PosUserID:        nullInt64Ptr(input.PosUserID),
		ClientEntryID:    clientEntryID,
		Type:             input.Type,
		Amount:           input.Amount.String(),
		Currency:         locationCurrency,
		ExchangeRate:     rate,
		BaseAmount:       baseAmount,
		BaseCurrency:     baseCurrency,
		PaymentMethod:    input.PaymentMethod,
		FromPlace:        from.Kind,
		FromPlaceID:      nullInt64Ptr(from.ID),
		ToPlace:          to.Kind,
		ToPlaceID:        nullInt64Ptr(to.ID),
		ReferenceNumber:  nullStringPtr(input.ReferenceNumber),
		ReceiptName:      nullStringPtr(input.ReceiptName),
		AttachmentUrl:    nullStringPtr(input.AttachmentURL),
		Description:      nullStringPtr(input.Description),
		Reason:           nullStringPtr(input.Reason),
		ReviewStatus:     input.ReviewStatus,
		ApprovedBy:       nullInt64Ptr(input.ApprovedBy),
		OccurredAt:       occurredAt,
	})
	if err != nil {
		var mysqlErr *mysql.MySQLError
		if errors.As(err, &mysqlErr) && mysqlErr.Number == mysqlErrDuplicateEntry && clientEntryID.Valid {
			return 0, domain.ErrDuplicateEntry
		}
		logger.Ctx(ctx).Error("Failed to create cash movement", logger.Error(err))
		return 0, err
	}
	return result.LastInsertId()
}

// AttachReceipt fills the receipt photo of a Register entry at branchID that
// has none, and reports whether it did.
func (r *Repository) AttachReceipt(ctx context.Context, businessID, branchID, id int64, attachmentURL string) (bool, error) {
	result, err := r.queries.AttachRegisterReceipt(ctx, sqlc.AttachRegisterReceiptParams{
		AttachmentUrl: sql.NullString{String: attachmentURL, Valid: true},
		BusinessID:    businessID,
		ID:            id,
		BranchID:      branchID,
	})
	if err != nil {
		logger.Ctx(ctx).Error("Failed to attach register receipt", logger.Error(err))
		return false, err
	}
	rows, err := result.RowsAffected()
	return rows == 1, err
}

// ListSafeBalances returns the cash in one location's safe per currency. A
// location outside the business reads as not found.
func (r *Repository) ListSafeBalances(ctx context.Context, businessID, locationID int64) ([]domain.PlaceBalance, error) {
	ok, err := r.refs.LocationExists(ctx, businessID, locationID)
	if err != nil {
		return nil, err
	}
	if !ok {
		return nil, domain.ErrLocationNotFound
	}
	rows, err := r.queries.ListSafeBalances(ctx, sqlc.ListSafeBalancesParams{BusinessID: businessID, LocationID: sql.NullInt64{Int64: locationID, Valid: true}})
	if err != nil {
		logger.Ctx(ctx).Error("Failed to list safe balances", logger.Error(err))
		return nil, err
	}
	balances := make([]domain.PlaceBalance, 0, len(rows))
	for _, row := range rows {
		amount, err := money.FromString(row.Balance)
		if err != nil {
			return nil, fmt.Errorf("safe balance %s: %w", row.Currency, err)
		}
		balances = append(balances, domain.PlaceBalance{Currency: row.Currency, Amount: amount})
	}
	return balances, nil
}

func toDomain(row sqlc.PosCashMovement) (domain.CashMovement, error) {
	amount, err := money.FromString(row.Amount)
	if err != nil {
		return domain.CashMovement{}, fmt.Errorf("cash movement %d amount: %w", row.ID, err)
	}
	m := domain.CashMovement{
		ID:               row.ID,
		BusinessID:       row.BusinessID,
		BranchID:         row.BranchID,
		TerminalID:       int64Ptr(row.TerminalID),
		SessionID:        row.SessionID,
		EmployeeID:       row.EmployeeID,
		RecordedByUserID: int64Ptr(row.RecordedByUserID),
		PosUserID:        int64Ptr(row.PosUserID),
		ClientEntryID:    stringPtr(row.ClientEntryID),
		Type:             row.Type,
		Amount:           amount,
		Currency:         row.Currency,
		BaseCurrency:     row.BaseCurrency,
		PaymentMethod:    row.PaymentMethod,
		From:             domain.Place{Kind: row.FromPlace, ID: int64Ptr(row.FromPlaceID)},
		To:               domain.Place{Kind: row.ToPlace, ID: int64Ptr(row.ToPlaceID)},
		ReferenceNumber:  stringPtr(row.ReferenceNumber),
		ReceiptName:      stringPtr(row.ReceiptName),
		AttachmentURL:    stringPtr(row.AttachmentUrl),
		Description:      stringPtr(row.Description),
		Reason:           stringPtr(row.Reason),
		ReviewStatus:     row.ReviewStatus,
		ApprovedBy:       int64Ptr(row.ApprovedBy),
		CreatedAt:        row.CreatedAt.Time,
	}
	if row.ExchangeRate.Valid {
		m.ExchangeRate = trimRate(row.ExchangeRate.String)
	}
	if row.BaseAmount.Valid {
		base, err := money.FromString(row.BaseAmount.String)
		if err != nil {
			return domain.CashMovement{}, fmt.Errorf("cash movement %d base amount: %w", row.ID, err)
		}
		m.BaseAmount = &base
	}
	if row.OccurredAt.Valid {
		occurred := row.OccurredAt.Time
		m.OccurredAt = &occurred
	}
	return m, nil
}

// trimRate drops the column's trailing zeros: "1.0000000000" reads as "1".
func trimRate(value string) string {
	if !strings.Contains(value, ".") {
		return value
	}
	value = strings.TrimRight(value, "0")
	return strings.TrimSuffix(value, ".")
}

func int64Ptr(value sql.NullInt64) *int64 {
	if !value.Valid {
		return nil
	}
	v := value.Int64
	return &v
}

func stringPtr(value sql.NullString) *string {
	if !value.Valid {
		return nil
	}
	v := value.String
	return &v
}

func nullInt64Ptr(value *int64) sql.NullInt64 {
	if value == nil || *value == 0 {
		return sql.NullInt64{}
	}
	return sql.NullInt64{Int64: *value, Valid: true}
}

func nullStringPtr(value *string) sql.NullString {
	if value == nil || strings.TrimSpace(*value) == "" {
		return sql.NullString{}
	}
	return sql.NullString{String: strings.TrimSpace(*value), Valid: true}
}
