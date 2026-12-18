package infrastructure

import (
	"context"
	"database/sql"
	"encoding/json"
	"errors"
	"time"

	"github.com/voxire/onion/internal/modules/pos/audit/internal/domain"
	"github.com/voxire/onion/internal/modules/pos/audit/internal/infrastructure/persistence/sqlc"
	"github.com/voxire/onion/internal/modules/pos/references"
	"github.com/voxire/onion/internal/platform/logger"
)

type Repository struct {
	queries *sqlc.Queries
	pool    *sql.DB
	refs    *references.Reader
}

func NewRepository(db *sql.DB) *Repository {
	pool := db
	return &Repository{
		queries: sqlc.New(pool),
		pool:    pool,
		refs:    references.NewReader(pool),
	}
}

// PlacesInBusiness reports whether the location and, when given, the
// register both belong to the business.
func (r *Repository) PlacesInBusiness(ctx context.Context, businessID, locationID int64, terminalID *int64) (bool, error) {
	if locationID > 0 {
		ok, err := r.refs.LocationExists(ctx, businessID, locationID)
		if err != nil || !ok {
			return false, err
		}
	}
	if terminalID != nil {
		return r.refs.TerminalExists(ctx, businessID, *terminalID)
	}
	return true, nil
}

func (r *Repository) List(ctx context.Context, filter domain.AuditLogFilter) ([]domain.AuditLog, error) {
	limit := filter.Limit
	if limit <= 0 {
		limit = 100
	}
	// A zero From or To leaves that end of the range open.
	from, to := filter.From, filter.To
	if from.IsZero() {
		from = time.Unix(0, 0).UTC()
	}
	if to.IsZero() {
		to = time.Date(9999, 1, 1, 0, 0, 0, 0, time.UTC)
	}
	var actionPattern sql.NullString
	if filter.Group != nil {
		actionPattern = sql.NullString{String: *filter.Group + ".%", Valid: true}
	}

	rows, err := r.queries.ListAuditLogs(ctx, sqlc.ListAuditLogsParams{
		BusinessID:      filter.BusinessID,
		FromTime:        sql.NullTime{Time: from, Valid: true},
		ToTime:          sql.NullTime{Time: to, Valid: true},
		BranchID:        nullInt64Ptr(filter.BranchID),
		TerminalID:      nullInt64Ptr(filter.TerminalID),
		EmployeeID:      nullInt64Ptr(filter.EmployeeID),
		ActionPattern:   actionPattern,
		Action:          nullStringPtr(filter.Action),
		EntityType:      nullStringPtr(filter.EntityType),
		CursorCreatedAt: nullTime(filter.CursorCreatedAt),
		CursorID:        nullInt64Ptr(filter.CursorID),
		Limit:           limit,
	})
	if err != nil {
		logger.Ctx(ctx).Error("Failed to list audit logs", logger.Error(err))
		return nil, err
	}

	logs := make([]domain.AuditLog, 0, len(rows))
	for _, row := range rows {
		l := domain.AuditLog{
			ID:               row.ID,
			BusinessID:       row.BusinessID,
			BranchID:         row.BranchID,
			TerminalID:       int64Ptr(row.TerminalID),
			SessionID:        int64Ptr(row.SessionID),
			EmployeeID:       row.EmployeeID,
			PosUserID:        int64Ptr(row.PosUserID),
			RecordedByUserID: int64Ptr(row.RecordedByUserID),
			Action:           row.Action,
			EntityType:       row.EntityType,
			EntityID:         int64Ptr(row.EntityID),
			Reason:           row.Reason,
			Note:             row.Note,
			BeforeState:      jsonText(row.BeforeState),
			AfterState:       jsonText(row.AfterState),
			CorrectsID:       int64Ptr(row.CorrectsID),
			CreatedAt:        row.CreatedAt.Time,
		}
		if raw := jsonText(row.Details); raw != nil {
			l.Details = &raw
		}
		if row.IpAddress.Valid {
			l.IPAddress = &row.IpAddress.String
		}
		if row.EmployeeName.Valid {
			l.EmployeeName = &row.EmployeeName.String
		}
		logs = append(logs, l)
	}
	return logs, nil
}

func (r *Repository) Create(ctx context.Context, input domain.AuditLogInput) (int64, error) {
	details := json.RawMessage("{}")
	if input.Details != nil {
		details = *input.Details
	}

	result, err := r.queries.CreateAuditLog(ctx, sqlc.CreateAuditLogParams{
		BusinessID:       input.BusinessID,
		BranchID:         input.BranchID,
		TerminalID:       nullInt64Ptr(input.TerminalID),
		SessionID:        nullInt64Ptr(input.SessionID),
		EmployeeID:       input.EmployeeID,
		PosUserID:        nullInt64Ptr(input.PosUserID),
		RecordedByUserID: nullInt64Ptr(input.RecordedByUserID),
		Action:           input.Action,
		EntityType:       input.EntityType,
		EntityID:         nullInt64Ptr(input.EntityID),
		Details:          details,
		Reason:           input.Reason,
		Note:             input.Note,
		BeforeState:      input.BeforeState,
		AfterState:       input.AfterState,
		CorrectsID:       nullInt64Ptr(input.CorrectsID),
		HistoryKey:       nullStringPtr(input.HistoryKey),
		IpAddress:        nullStringPtr(input.IPAddress),
	})
	if err != nil {
		logger.Ctx(ctx).Error("Failed to create audit log", logger.Error(err))
		return 0, err
	}
	return result.LastInsertId()
}

// HistoryAfter returns the after state of the business's line with this key,
// and whether the line exists.
func (r *Repository) HistoryAfter(ctx context.Context, businessID int64, key string) (json.RawMessage, bool, error) {
	after, err := r.queries.GetHistoryLineAfter(ctx, sqlc.GetHistoryLineAfterParams{
		BusinessID: businessID,
		HistoryKey: sql.NullString{String: key, Valid: true},
	})
	if errors.Is(err, sql.ErrNoRows) {
		return nil, false, nil
	}
	if err != nil {
		return nil, false, err
	}
	return after, true, nil
}

// HistoryLineID returns the id of the business's line with this key, and
// whether the line exists.
func (r *Repository) HistoryLineID(ctx context.Context, businessID int64, key string) (int64, bool, error) {
	id, err := r.queries.GetHistoryLineID(ctx, sqlc.GetHistoryLineIDParams{
		BusinessID: businessID,
		HistoryKey: sql.NullString{String: key, Valid: true},
	})
	if errors.Is(err, sql.ErrNoRows) {
		return 0, false, nil
	}
	return id, err == nil, err
}

func nullStringPtr(v *string) sql.NullString {
	if v == nil {
		return sql.NullString{}
	}
	return sql.NullString{String: *v, Valid: true}
}

func nullInt64Ptr(v *int64) sql.NullInt64 {
	if v == nil {
		return sql.NullInt64{}
	}
	return sql.NullInt64{Int64: *v, Valid: true}
}

// jsonText reads a JSON column the query cast to text: nil when the column
// is NULL, which the driver cannot scan into json.RawMessage.
func jsonText(value interface{}) json.RawMessage {
	switch v := value.(type) {
	case []byte:
		if len(v) == 0 {
			return nil
		}
		return json.RawMessage(append([]byte(nil), v...))
	case string:
		if v == "" {
			return nil
		}
		return json.RawMessage(v)
	default:
		return nil
	}
}

func int64Ptr(v sql.NullInt64) *int64 {
	if !v.Valid {
		return nil
	}
	value := v.Int64
	return &value
}

func nullTime(v *time.Time) sql.NullTime {
	if v == nil {
		return sql.NullTime{}
	}

	return sql.NullTime{Time: *v, Valid: true}
}
