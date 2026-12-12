package infrastructure

import (
	"context"
	"database/sql"
	"errors"
	"strings"

	"github.com/voxire/onion/internal/modules/erp/internal/outbox"

	"github.com/voxire/onion/internal/contracts/audit"
	"github.com/voxire/onion/internal/modules/erp/suppliers/internal/domain"
	"github.com/voxire/onion/internal/modules/erp/suppliers/internal/infrastructure/persistence/sqlc"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/sqlutil"
)

type Repository struct {
	queries *sqlc.Queries
	pool    *sql.DB
}

func NewRepository(db *sql.DB) *Repository {
	pool := db

	return &Repository{
		queries: sqlc.New(pool),
		pool:    pool,
	}
}

func (r *Repository) ListSuppliers(ctx context.Context, businessID int64, limit, offset int) ([]domain.Supplier, bool, error) {
	rows, err := r.queries.ListSuppliersPaginated(ctx, sqlc.ListSuppliersPaginatedParams{
		BusinessID: businessID,
		Limit:      int32(limit + 1), // #nosec G115 -- Reviewed width conversion uses validated application limits and the established database or contract field width.
		Offset:     int32(offset),    // #nosec G115 -- Reviewed width conversion uses validated application limits and the established database or contract field width.
	})
	if err != nil {
		logger.Ctx(ctx).Error("Failed to list suppliers", logger.Error(err))
		return nil, false, err
	}

	suppliers := make([]domain.Supplier, 0, limit+1)
	for _, row := range rows {
		suppliers = append(suppliers, supplierFromRow(row))
	}

	hasMore := len(suppliers) > limit
	if hasMore {
		suppliers = suppliers[:limit]
	}

	return suppliers, hasMore, nil
}

func (r *Repository) CreateSupplier(ctx context.Context, businessID int64, input domain.SupplierInput, events ...audit.Event) (id int64, err error) {
	tx, err := r.pool.BeginTx(ctx, nil)
	if err != nil {
		return 0, err
	}
	defer func() {
		if err != nil {
			_ = tx.Rollback()
		}
	}()

	result, err := r.queries.WithTx(tx).CreateSupplier(ctx, sqlc.CreateSupplierParams{
		OwnerID:      businessID,
		BusinessID:   businessID,
		Name:         input.Name,
		Email:        sqlutil.NullString(input.Email),
		Phone:        sqlutil.NullString(input.Phone),
		Address:      sqlutil.NullString(input.Address),
		City:         sqlutil.NullString(input.City),
		Country:      sqlutil.NullString(input.Country),
		TaxID:        sqlutil.NullString(input.TaxID),
		PaymentTerms: sqlutil.NullString(input.PaymentTerms),
		Notes:        sqlutil.NullString(input.Notes),
		IsActive:     sql.NullBool{Bool: input.IsActive, Valid: true},
	})
	if err != nil {
		logger.Ctx(ctx).Error("Failed to create supplier", logger.Error(err))
		return 0, err
	}

	id, err = result.LastInsertId()
	if err != nil {
		return 0, err
	}
	if err = appendSupplierAuditEvents(ctx, tx, events, id); err != nil {
		return 0, err
	}
	if err = tx.Commit(); err != nil {
		return 0, err
	}
	return id, nil
}

func (r *Repository) UpdateSupplier(ctx context.Context, businessID, id int64, input domain.SupplierInput, events ...audit.Event) (err error) {
	tx, err := r.pool.BeginTx(ctx, nil)
	if err != nil {
		return err
	}
	defer func() {
		if err != nil {
			_ = tx.Rollback()
		}
	}()

	err = r.queries.WithTx(tx).UpdateSupplier(ctx, sqlc.UpdateSupplierParams{
		Name:         input.Name,
		Email:        sqlutil.NullString(input.Email),
		Phone:        sqlutil.NullString(input.Phone),
		Address:      sqlutil.NullString(input.Address),
		City:         sqlutil.NullString(input.City),
		Country:      sqlutil.NullString(input.Country),
		TaxID:        sqlutil.NullString(input.TaxID),
		PaymentTerms: sqlutil.NullString(input.PaymentTerms),
		Notes:        sqlutil.NullString(input.Notes),
		IsActive:     sql.NullBool{Bool: input.IsActive, Valid: true},
		BusinessID:   businessID,
		ID:           id,
	})
	if err != nil {
		logger.Ctx(ctx).Error("Failed to update supplier", logger.Error(err))
		return err
	}
	if err = appendSupplierAuditEvents(ctx, tx, events, id); err != nil {
		return err
	}
	err = tx.Commit()
	return err
}

func (r *Repository) DeleteSupplier(ctx context.Context, businessID, id int64, events ...audit.Event) (err error) {
	tx, err := r.pool.BeginTx(ctx, nil)
	if err != nil {
		return err
	}
	defer func() {
		if err != nil {
			_ = tx.Rollback()
		}
	}()

	err = r.queries.WithTx(tx).DeleteSupplier(ctx, sqlc.DeleteSupplierParams{
		BusinessID: businessID,
		ID:         id,
	})
	if err != nil {
		logger.Ctx(ctx).Error("Failed to delete supplier",
			logger.Any("business_id", businessID),
			logger.Any("supplier_id", id),
			logger.Error(err),
		)
		return err
	}
	if err = appendSupplierAuditEvents(ctx, tx, events, id); err != nil {
		return err
	}
	err = tx.Commit()
	return err
}

func appendSupplierAuditEvents(ctx context.Context, tx *sql.Tx, events []audit.Event, entityID int64) error {
	for _, event := range events {
		event.EntityID = entityID
		switch value := event.OldValues.(type) {
		case domain.Supplier:
			event.OldValues = supplierSnapshotOf(value)
		case domain.SupplierInput:
			event.OldValues = supplierInputSnapshotOf(value)
		}
		switch value := event.NewValues.(type) {
		case domain.Supplier:
			event.NewValues = supplierSnapshotOf(value)
		case domain.SupplierInput:
			event.NewValues = supplierInputSnapshotOf(value)
		}
		if err := outbox.AppendAuditTx(ctx, tx, event); err != nil {
			return err
		}
	}
	return nil
}

// CountSuppliers returns the total number of suppliers for the given business.
// Pass activeOnly=true to count only active suppliers.
func (r *Repository) CountSuppliers(ctx context.Context, businessID int64, activeOnly bool) (int64, error) {
	var count int64
	var err error

	if activeOnly {
		count, err = r.queries.CountActiveSuppliers(ctx, businessID)
	} else {
		count, err = r.queries.CountSuppliers(ctx, businessID)
	}

	if err != nil {
		logger.Ctx(ctx).Error("Failed to count suppliers", logger.Error(err))
		return 0, err
	}

	return count, nil
}

// GetSupplierByID fetches a single supplier by its primary key for the given business.
// Returns ErrSupplierNotFound when no matching row exists.
func (r *Repository) GetSupplierByID(ctx context.Context, businessID, id int64) (domain.Supplier, error) {
	row, err := r.queries.GetSupplierByID(ctx, sqlc.GetSupplierByIDParams{
		BusinessID: businessID,
		ID:         id,
	})
	if err != nil {
		if errors.Is(err, sql.ErrNoRows) {
			return domain.Supplier{}, domain.ErrSupplierNotFound
		}
		logger.Ctx(ctx).Error("Failed to get supplier by ID", logger.Error(err))
		return domain.Supplier{}, err
	}

	return supplierFromRow(row), nil
}

// supplierFromRow maps a sqlc-generated erp_suppliers row to the domain model,
// collapsing nullable columns to their zero value when NULL.
func supplierFromRow(row sqlc.ErpSupplier) domain.Supplier {
	s := domain.Supplier{
		ID:         row.ID,
		OwnerID:    row.OwnerID,
		BusinessID: row.BusinessID,
		Name:       row.Name,
	}

	if row.Email.Valid {
		s.Email = row.Email.String
	}
	if row.Phone.Valid {
		s.Phone = row.Phone.String
	}
	if row.Address.Valid {
		s.Address = row.Address.String
	}
	if row.City.Valid {
		s.City = row.City.String
	}
	if row.Country.Valid {
		s.Country = row.Country.String
	}
	if row.TaxID.Valid {
		s.TaxID = row.TaxID.String
	}
	if row.PaymentTerms.Valid {
		s.PaymentTerms = row.PaymentTerms.String
	}
	if row.Notes.Valid {
		s.Notes = row.Notes.String
	}
	if row.IsActive.Valid {
		s.IsActive = row.IsActive.Bool
	}
	if row.CreatedAt.Valid {
		s.CreatedAt = row.CreatedAt.Time
	}
	if row.UpdatedAt.Valid {
		s.UpdatedAt = row.UpdatedAt.Time
	}

	return s
}

// SearchActiveByName lists active suppliers whose name contains query, for
// the POS Register. An empty query lists every active supplier.
func (r *Repository) SearchActiveByName(ctx context.Context, businessID int64, query string, limit, offset int) ([]domain.SupplierPick, bool, error) {
	rows, err := r.queries.SearchActiveSuppliersByName(ctx, sqlc.SearchActiveSuppliersByNameParams{
		BusinessID: businessID,
		Name:       "%" + escapeLike(query) + "%",
		Limit:      int32(limit + 1), // #nosec G115 -- the application caps limit well inside int32.
		Offset:     int32(offset),    // #nosec G115 -- the application caps offset well inside int32.
	})
	if err != nil {
		logger.Ctx(ctx).Error("Failed to search suppliers", logger.Error(err))
		return nil, false, err
	}
	picks := make([]domain.SupplierPick, 0, len(rows))
	for _, row := range rows {
		picks = append(picks, domain.SupplierPick{ID: row.ID, Name: row.Name, Phone: row.Phone.String})
	}
	hasMore := len(picks) > limit
	if hasMore {
		picks = picks[:limit]
	}
	return picks, hasMore, nil
}

// FindActiveByName returns the business's active supplier with this name,
// ignoring case, or ErrSupplierNotFound.
func (r *Repository) FindActiveByName(ctx context.Context, businessID int64, name string) (domain.SupplierPick, error) {
	row, err := r.queries.FindActiveSupplierByName(ctx, sqlc.FindActiveSupplierByNameParams{BusinessID: businessID, Name: name})
	if errors.Is(err, sql.ErrNoRows) {
		return domain.SupplierPick{}, domain.ErrSupplierNotFound
	}
	if err != nil {
		return domain.SupplierPick{}, err
	}
	return domain.SupplierPick{ID: row.ID, Name: row.Name, Phone: row.Phone.String}, nil
}

// escapeLike makes the typed text match literally inside a LIKE pattern.
func escapeLike(s string) string {
	return strings.NewReplacer(`\`, `\\`, `%`, `\%`, `_`, `\_`).Replace(s)
}
