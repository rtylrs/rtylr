package infrastructure

import (
	"context"
	"database/sql"
	"errors"

	"github.com/go-sql-driver/mysql"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/infrastructure/persistence/sqlc"
	"github.com/voxire/onion/internal/platform/logger"
)

// F-A: per-project custom statuses.
//
// Every method passes businessID into the query. The sqlc params make that hard
// to forget, but not impossible: onion#929 shipped a write that built its input
// without BusinessID, and because the column defaults to 0 on the older tables
// the row was stored and then never matched a read. flow_statuses has no such
// default, so the same mistake here fails loudly.

func statusFromRow(id, businessID, projectID int64, name string, bucket sqlc.FlowStatusesBucket,
	legacy sqlc.FlowStatusesLegacyStatus, color string, sortOrder int32, isDefault bool,
	createdBy int64, createdAt sql.NullTime,
) domain.Status {
	s := domain.Status{
		ID:           id,
		BusinessID:   businessID,
		ProjectID:    projectID,
		Name:         name,
		Bucket:       string(bucket),
		LegacyStatus: string(legacy),
		Color:        color,
		SortOrder:    sortOrder,
		IsDefault:    isDefault,
		CreatedBy:    createdBy,
	}
	if createdAt.Valid {
		s.CreatedAt = createdAt.Time.UTC().Format("2006-01-02T15:04:05Z")
	}
	return s
}

// ListStatusesByProject returns a project's set in sort order.
//
// An empty slice is the expected result for a project that has not configured
// any, and means "fall back to the built-in string statuses". It is not an
// error and must never be reported as one.
func (r *Repository) ListStatusesByProject(ctx context.Context, businessID, projectID int64) ([]domain.Status, error) {
	rows, err := r.queries.ListStatusesByProject(ctx, sqlc.ListStatusesByProjectParams{
		BusinessID: businessID,
		ProjectID:  projectID,
	})
	if err != nil {
		logger.Ctx(ctx).Error("ListStatusesByProject failed", logger.Error(err))
		return nil, err
	}
	out := make([]domain.Status, 0, len(rows))
	for _, row := range rows {
		out = append(out, statusFromRow(row.ID, row.BusinessID, row.ProjectID, row.Name,
			row.Bucket, row.LegacyStatus, row.Color, row.SortOrder, row.IsDefault,
			row.CreatedBy, row.CreatedAt))
	}
	return out, nil
}

// GetStatusByID returns one status, scoped to the caller's business.
func (r *Repository) GetStatusByID(ctx context.Context, id, businessID int64) (domain.Status, error) {
	row, err := r.queries.GetStatusByID(ctx, sqlc.GetStatusByIDParams{ID: id, BusinessID: businessID})
	if errors.Is(err, sql.ErrNoRows) {
		return domain.Status{}, domain.ErrStatusNotFound
	}
	if err != nil {
		logger.Ctx(ctx).Error("GetStatusByID failed", logger.Error(err))
		return domain.Status{}, err
	}
	return statusFromRow(row.ID, row.BusinessID, row.ProjectID, row.Name, row.Bucket,
		row.LegacyStatus, row.Color, row.SortOrder, row.IsDefault, row.CreatedBy, row.CreatedAt), nil
}

func isDuplicateKey(err error) bool {
	var mysqlErr *mysql.MySQLError
	return errors.As(err, &mysqlErr) && mysqlErr.Number == 1062
}

// CreateStatus inserts a status and returns it.
//
// Runs in a transaction because is_default is at most one per project and MySQL
// cannot express that as a partial unique index: clearing the flag and setting
// it have to be one atomic step, or two concurrent creates leave a project with
// two defaults and a new task landing on whichever the read happens to find.
func (r *Repository) CreateStatus(ctx context.Context, businessID, createdBy int64, in domain.StatusInput) (domain.Status, error) {
	tx, err := r.pool.BeginTx(ctx, nil)
	if err != nil {
		return domain.Status{}, err
	}
	defer func() { _ = tx.Rollback() }()
	q := r.queries.WithTx(tx)

	sortOrder := in.SortOrder
	if !in.SortOrderSet {
		next, nextErr := q.NextStatusSortOrder(ctx, sqlc.NextStatusSortOrderParams{
			BusinessID: businessID, ProjectID: in.ProjectID,
		})
		if nextErr != nil {
			logger.Ctx(ctx).Error("NextStatusSortOrder failed", logger.Error(nextErr))
			return domain.Status{}, nextErr
		}
		sortOrder = int32(next) // #nosec G115 -- Reviewed width conversion uses validated application limits and the established database or contract field width.
	}

	if in.IsDefault {
		if _, clearErr := q.ClearProjectDefaultStatus(ctx, sqlc.ClearProjectDefaultStatusParams{
			BusinessID: businessID, ProjectID: in.ProjectID,
		}); clearErr != nil {
			logger.Ctx(ctx).Error("ClearProjectDefaultStatus failed", logger.Error(clearErr))
			return domain.Status{}, clearErr
		}
	}

	res, err := q.CreateStatus(ctx, sqlc.CreateStatusParams{
		BusinessID:   businessID,
		ProjectID:    in.ProjectID,
		Name:         in.Name,
		Bucket:       sqlc.FlowStatusesBucket(in.Bucket),
		LegacyStatus: sqlc.FlowStatusesLegacyStatus(in.LegacyStatus),
		Color:        in.Color,
		SortOrder:    sortOrder,
		IsDefault:    in.IsDefault,
		CreatedBy:    createdBy,
	})
	if err != nil {
		if isDuplicateKey(err) {
			return domain.Status{}, domain.ErrStatusNameTaken
		}
		logger.Ctx(ctx).Error("CreateStatus failed", logger.Error(err))
		return domain.Status{}, err
	}
	id, err := res.LastInsertId()
	if err != nil {
		return domain.Status{}, err
	}
	if err := tx.Commit(); err != nil {
		return domain.Status{}, err
	}

	return r.GetStatusByID(ctx, id, businessID)
}

// UpdateStatus replaces a status. Same transaction reasoning as CreateStatus.
func (r *Repository) UpdateStatus(ctx context.Context, id, businessID, projectID int64, in domain.StatusInput) (domain.Status, error) {
	tx, err := r.pool.BeginTx(ctx, nil)
	if err != nil {
		return domain.Status{}, err
	}
	defer func() { _ = tx.Rollback() }()
	q := r.queries.WithTx(tx)

	if in.IsDefault {
		if _, clearErr := q.ClearProjectDefaultStatus(ctx, sqlc.ClearProjectDefaultStatusParams{
			BusinessID: businessID, ProjectID: projectID,
		}); clearErr != nil {
			logger.Ctx(ctx).Error("ClearProjectDefaultStatus failed", logger.Error(clearErr))
			return domain.Status{}, clearErr
		}
	}

	res, err := q.UpdateStatus(ctx, sqlc.UpdateStatusParams{
		Name:         in.Name,
		Bucket:       sqlc.FlowStatusesBucket(in.Bucket),
		LegacyStatus: sqlc.FlowStatusesLegacyStatus(in.LegacyStatus),
		Color:        in.Color,
		SortOrder:    in.SortOrder,
		IsDefault:    in.IsDefault,
		ID:           id,
		BusinessID:   businessID,
	})
	if err != nil {
		if isDuplicateKey(err) {
			return domain.Status{}, domain.ErrStatusNameTaken
		}
		logger.Ctx(ctx).Error("UpdateStatus failed", logger.Error(err))
		return domain.Status{}, err
	}
	// A zero-row update means the id does not belong to this business. Reported
	// as not-found rather than success, because returning success here is how a
	// caller concludes a write landed when it never did.
	affected, err := res.RowsAffected()
	if err != nil {
		return domain.Status{}, err
	}
	if affected == 0 {
		return domain.Status{}, domain.ErrStatusNotFound
	}
	if err := tx.Commit(); err != nil {
		return domain.Status{}, err
	}
	return r.GetStatusByID(ctx, id, businessID)
}

// ReorderStatuses rewrites a project's whole order in one transaction, setting
// sort_order to index*StatusOrderSpacing. The set is read with FOR UPDATE and
// validated inside the transaction, so a status created or deleted after the
// caller loaded the board fails the check instead of keeping a stale position.
func (r *Repository) ReorderStatuses(ctx context.Context, businessID, projectID int64, ids []int64) ([]domain.Status, error) {
	tx, err := r.pool.BeginTx(ctx, nil)
	if err != nil {
		return nil, err
	}
	defer func() { _ = tx.Rollback() }()

	rows, err := tx.QueryContext(ctx,
		"SELECT id FROM flow_statuses WHERE project_id = ? AND business_id = ? FOR UPDATE",
		projectID, businessID)
	if err != nil {
		logger.Ctx(ctx).Error("ReorderStatuses lock failed", logger.Error(err))
		return nil, err
	}
	var current []domain.Status
	for rows.Next() {
		var s domain.Status
		if scanErr := rows.Scan(&s.ID); scanErr != nil {
			_ = rows.Close()
			return nil, scanErr
		}
		current = append(current, s)
	}
	if closeErr := rows.Close(); closeErr != nil {
		return nil, closeErr
	}
	if rowsErr := rows.Err(); rowsErr != nil {
		return nil, rowsErr
	}
	if err := domain.ValidateStatusOrder(current, ids); err != nil {
		return nil, err
	}

	for i, id := range ids {
		if _, err := tx.ExecContext(ctx,
			"UPDATE flow_statuses SET sort_order = ? WHERE id = ? AND project_id = ? AND business_id = ?",
			i*domain.StatusOrderSpacing, id, projectID, businessID); err != nil {
			logger.Ctx(ctx).Error("ReorderStatuses update failed", logger.Error(err))
			return nil, err
		}
	}
	if err := tx.Commit(); err != nil {
		return nil, err
	}
	return r.ListStatusesByProject(ctx, businessID, projectID)
}

// DeleteStatus removes a status. Its tasks move to moveToID, which is required
// when it has any, and a project's last done status cannot be deleted. Returns
// how many tasks moved.
func (r *Repository) DeleteStatus(ctx context.Context, id, businessID, moveToID, actorID int64) (int64, error) {
	existing, err := r.GetStatusByID(ctx, id, businessID)
	if err != nil {
		return 0, err
	}
	tx, err := r.pool.BeginTx(ctx, nil)
	if err != nil {
		return 0, err
	}
	defer func() { _ = tx.Rollback() }()
	moved, err := deleteStatusTx(ctx, tx, existing, moveToID, actorID, func(target int64) (domain.Status, error) {
		return r.GetStatusByID(ctx, target, businessID)
	})
	if err != nil {
		if !errors.Is(err, domain.ErrStatusInUse) && !errors.Is(err, domain.ErrLastDoneStatus) && !errors.Is(err, domain.ErrStatusMoveTarget) {
			logger.Ctx(ctx).Error("DeleteStatus failed", logger.Error(err))
		}
		return 0, err
	}
	if err := tx.Commit(); err != nil {
		return 0, err
	}
	return moved, nil
}

// SetTaskStatusID applies a custom status to a task, or clears it when statusID
// is zero, and writes the matching built-in string status in the same statement.
//
// legacyStatus is resolved by the caller from the status row, so the two columns
// cannot drift. Letting them drift is how a task shows one status on the board
// and another in a report.
func (r *Repository) SetTaskStatusID(ctx context.Context, taskID, businessID, statusID int64, legacyStatus string) error {
	params := sqlc.SetTaskStatusIDParams{
		StatusID:   sql.NullInt64{Int64: statusID, Valid: statusID != 0},
		Status:     sqlc.NullFlowTasksStatus{FlowTasksStatus: sqlc.FlowTasksStatus(legacyStatus), Valid: legacyStatus != ""},
		ID:         taskID,
		BusinessID: businessID,
	}
	res, err := r.queries.SetTaskStatusID(ctx, params)
	if err != nil {
		logger.Ctx(ctx).Error("SetTaskStatusID failed", logger.Error(err))
		return err
	}
	affected, err := res.RowsAffected()
	if err != nil {
		return err
	}
	// MySQL counts changed rows, so a task already on the status reports zero.
	if affected == 0 {
		var one int
		err := r.pool.QueryRowContext(ctx, "SELECT 1 FROM flow_tasks WHERE id = ? AND business_id = ?", taskID, businessID).Scan(&one)
		if errors.Is(err, sql.ErrNoRows) {
			return domain.ErrStatusNotFound
		}
		if err != nil {
			return err
		}
	}
	// Clearing a custom status re-picks the project status that matches the
	// built-in one; either way section_id and completed_at follow.
	if statusID == 0 {
		return syncTaskFromLegacy(ctx, r.pool, taskID)
	}
	_, err = r.pool.ExecContext(ctx, `UPDATE flow_tasks t
SET t.section_id = t.status_id,
    t.completed_at = CASE WHEN t.status = 'done' AND t.completed_at IS NULL THEN NOW()
                          WHEN t.status <> 'done' THEN NULL ELSE t.completed_at END
WHERE t.id = ? AND t.business_id = ?`, taskID, businessID)
	return err
}
