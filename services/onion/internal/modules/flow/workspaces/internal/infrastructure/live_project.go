package infrastructure

import (
	"context"
	"database/sql"
	"errors"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
)

// inLiveProject runs write while the project cannot go to the recycle bin, and
// refuses it when the project is already there. The lock is shared: new tasks
// wait for an archive, not for each other.
func (r *Repository) inLiveProject(ctx context.Context, projectID int64, write func(*sql.Tx) error) error {
	tx, err := r.pool.BeginTx(ctx, nil)
	if err != nil {
		return err
	}
	defer tx.Rollback() //nolint:errcheck // a no-op after the commit

	var archivedAt sql.NullTime
	err = tx.QueryRowContext(ctx, "SELECT archived_at FROM flow_projects WHERE id = ? FOR SHARE", projectID).Scan(&archivedAt)
	if errors.Is(err, sql.ErrNoRows) {
		return domain.ErrProjectNotFound
	}
	if err != nil {
		return err
	}
	if archivedAt.Valid {
		return domain.ErrProjectInRecycleBin
	}
	if err := write(tx); err != nil {
		return err
	}
	return tx.Commit()
}

// archivedTaskProject returns the project of an archived task, or 0 when the
// task is not archived.
func (r *Repository) archivedTaskProject(ctx context.Context, taskID, businessID int64) (int64, error) {
	var projectID int64
	err := r.pool.QueryRowContext(ctx, "SELECT project_id FROM flow_tasks WHERE id = ? AND business_id = ? AND archived = TRUE",
		taskID, businessID).Scan(&projectID)
	if errors.Is(err, sql.ErrNoRows) {
		return 0, nil
	}
	return projectID, err
}
