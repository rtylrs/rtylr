// Package infrastructure stores the reason lists in MySQL.
package infrastructure

import (
	"context"
	"database/sql"
	"errors"
	"fmt"

	"github.com/go-sql-driver/mysql"

	"github.com/voxire/onion/internal/modules/pos/reasons/internal/domain"
)

// mysqlDuplicateEntry is MySQL's error number for a unique key violation.
const mysqlDuplicateEntry = 1062

type Repository struct {
	db *sql.DB
}

func NewRepository(db *sql.DB) *Repository {
	return &Repository{db: db}
}

type querier interface {
	QueryContext(ctx context.Context, query string, args ...any) (*sql.Rows, error)
	QueryRowContext(ctx context.Context, query string, args ...any) *sql.Row
}

// Get reads a business's current list for kind, or the built-in reasons when
// the owner never saved one.
func (r *Repository) Get(ctx context.Context, businessID int64, kind string) (domain.List, error) {
	return readCurrent(ctx, r.db, businessID, kind)
}

func readCurrent(ctx context.Context, db querier, businessID int64, kind string) (domain.List, error) {
	var listID, version int64
	err := db.QueryRowContext(ctx, `
		SELECT id, version FROM pos_reason_lists
		WHERE business_id = ? AND kind = ?
		ORDER BY version DESC LIMIT 1`, businessID, kind,
	).Scan(&listID, &version)
	if errors.Is(err, sql.ErrNoRows) {
		return domain.Defaults(kind), nil
	}
	if err != nil {
		return domain.List{}, fmt.Errorf("read reason list: %w", err)
	}
	// A list holds at most domain.MaxReasons, which every save checks.
	rows, err := db.QueryContext(ctx, `
		SELECT COALESCE(code, ''), COALESCE(label, '') FROM pos_reason_list_items
		WHERE business_id = ? AND list_id = ?
		ORDER BY position
		LIMIT ?`, businessID, listID, domain.MaxReasons)
	if err != nil {
		return domain.List{}, fmt.Errorf("read reasons: %w", err)
	}
	defer rows.Close()
	out := domain.List{Kind: kind, Version: version, Reasons: []domain.Reason{}}
	for rows.Next() {
		var reason domain.Reason
		if err := rows.Scan(&reason.Code, &reason.Label); err != nil {
			return domain.List{}, fmt.Errorf("scan reason: %w", err)
		}
		out.Reasons = append(out.Reasons, reason)
	}
	if err := rows.Err(); err != nil {
		return domain.List{}, fmt.Errorf("iterate reasons: %w", err)
	}
	return out, nil
}

// Save adds the list's next version. A save that started from an older
// version is a conflict; so is losing the race for the same new version,
// which the unique key on (business, kind, version) decides.
func (r *Repository) Save(ctx context.Context, input domain.SaveInput) (out domain.List, err error) {
	tx, err := r.db.BeginTx(ctx, nil)
	if err != nil {
		return domain.List{}, err
	}
	defer func() {
		if err != nil {
			_ = tx.Rollback()
		}
	}()

	var current int64
	if err = tx.QueryRowContext(ctx,
		"SELECT COALESCE(MAX(version), 0) FROM pos_reason_lists WHERE business_id = ? AND kind = ?",
		input.BusinessID, input.Kind,
	).Scan(&current); err != nil {
		return domain.List{}, fmt.Errorf("read reason list version: %w", err)
	}
	if current != input.BaseVersion {
		return domain.List{}, domain.ErrVersionConflict
	}

	result, err := tx.ExecContext(ctx,
		"INSERT INTO pos_reason_lists (business_id, kind, version, created_by) VALUES (?, ?, ?, ?)",
		input.BusinessID, input.Kind, current+1, input.UserID)
	var mysqlErr *mysql.MySQLError
	if errors.As(err, &mysqlErr) && mysqlErr.Number == mysqlDuplicateEntry {
		return domain.List{}, domain.ErrVersionConflict
	}
	if err != nil {
		return domain.List{}, fmt.Errorf("insert reason list version: %w", err)
	}
	listID, err := result.LastInsertId()
	if err != nil {
		return domain.List{}, fmt.Errorf("read reason list id: %w", err)
	}
	for position, reason := range input.Reasons {
		if _, err = tx.ExecContext(ctx, `
			INSERT INTO pos_reason_list_items (business_id, list_id, position, code, label)
			VALUES (?, ?, ?, NULLIF(?, ''), NULLIF(?, ''))`,
			input.BusinessID, listID, position, reason.Code, reason.Label,
		); err != nil {
			return domain.List{}, fmt.Errorf("insert reason: %w", err)
		}
	}

	if out, err = readCurrent(ctx, tx, input.BusinessID, input.Kind); err != nil {
		return domain.List{}, err
	}
	if err = tx.Commit(); err != nil {
		return domain.List{}, fmt.Errorf("commit reason list: %w", err)
	}
	return out, nil
}
