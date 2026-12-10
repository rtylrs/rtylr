package infrastructure

import (
	"context"
	"database/sql"

	"github.com/voxire/onion/internal/modules/pos/floors/internal/domain"
	"github.com/voxire/onion/internal/modules/pos/floors/internal/infrastructure/persistence/sqlc"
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

func (r *Repository) List(ctx context.Context, businessID, branchID int64) ([]domain.Floor, error) {
	rows, err := r.queries.ListFloorsByBranch(ctx, sqlc.ListFloorsByBranchParams{
		BusinessID: businessID,
		BranchID:   branchID,
	})
	if err != nil {
		logger.Ctx(ctx).Error("Failed to list floors", logger.Error(err))
		return nil, err
	}

	floors := make([]domain.Floor, 0, len(rows))
	for _, row := range rows {
		floors = append(floors, domain.Floor{
			ID:         row.ID,
			BusinessID: row.BusinessID,
			BranchID:   row.BranchID,
			Name:       row.Name,
			SortOrder:  int(row.SortOrder.Int32),
			IsActive:   row.IsActive.Bool,
			CreatedAt:  row.CreatedAt.Time,
		})
	}
	return floors, nil
}

func (r *Repository) Create(ctx context.Context, input domain.FloorInput) (int64, error) {
	if input.BranchID > 0 {
		ok, err := r.refs.LocationExists(ctx, input.BusinessID, input.BranchID)
		if err != nil {
			return 0, err
		}
		if !ok {
			return 0, domain.ErrLocationNotFound
		}
	}
	result, err := r.queries.CreateFloor(ctx, sqlc.CreateFloorParams{
		BusinessID: input.BusinessID,
		BranchID:   input.BranchID,
		Name:       input.Name,
		SortOrder:  sql.NullInt32{Int32: int32(input.SortOrder), Valid: true}, // #nosec G115 -- Reviewed width conversion uses validated application limits and the established database or contract field width.
	})
	if err != nil {
		logger.Ctx(ctx).Error("Failed to create floor", logger.Error(err))
		return 0, err
	}
	return result.LastInsertId()
}

func (r *Repository) Update(ctx context.Context, input domain.FloorUpdateInput) error {
	res, err := r.queries.UpdateFloor(ctx, sqlc.UpdateFloorParams{
		Name:       input.Name,
		SortOrder:  sql.NullInt32{Int32: int32(input.SortOrder), Valid: true}, // #nosec G115 -- Reviewed width conversion uses validated application limits and the established database or contract field width.
		ID:         input.ID,
		BusinessID: input.BusinessID,
	})
	if err != nil {
		logger.Ctx(ctx).Error("Failed to update floor", logger.Error(err))
		return err
	}
	affected, err := res.RowsAffected()
	if err != nil {
		return err
	}
	if affected == 0 {
		var exists bool
		if err := r.pool.QueryRowContext(ctx, `SELECT EXISTS(SELECT 1 FROM pos_floors WHERE id = ? AND business_id = ?)`, input.ID, input.BusinessID).Scan(&exists); err != nil {
			return err
		}
		if !exists {
			return domain.ErrFloorNotFound
		}
	}
	return nil
}

func (r *Repository) Delete(ctx context.Context, businessID, id int64) error {
	err := r.queries.SoftDeleteFloor(ctx, sqlc.SoftDeleteFloorParams{
		ID:         id,
		BusinessID: businessID,
	})
	if err != nil {
		logger.Ctx(ctx).Error("Failed to soft delete floor", logger.Error(err))
		return err
	}
	return nil
}
