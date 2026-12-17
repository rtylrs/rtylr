package infrastructure

import (
	"context"
	"database/sql"
	"errors"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/infrastructure/persistence/sqlc"
	"github.com/voxire/onion/internal/platform/logger"
)

// unfinishedCycleTasksSQL selects the tasks completing a cycle needs a decision
// for. Archived tasks and subtasks are in it: they are in the cycle too. The
// parameters are the business and the cycle.
const unfinishedCycleTasksSQL = ` FROM flow_cycle_tasks ct
  JOIN flow_tasks t ON t.id = ct.task_id AND t.business_id = ?
  LEFT JOIN flow_statuses fs ON fs.id = t.status_id AND fs.project_id = t.project_id
 WHERE ct.cycle_id = ? AND COALESCE(` + taskBucketSQL + `, '') NOT IN ('done', 'cancelled')`

const cycleTaskOrderSQL = ` ORDER BY ct.sort_rank, ct.added_at, ct.task_id`

// ListUnfinishedCycleTasks returns a page of those tasks in plan order, and how
// many there are.
func (r *Repository) ListUnfinishedCycleTasks(ctx context.Context, businessID, cycleID, limit, offset int64) ([]domain.UnfinishedCycleTask, int64, error) {
	var total int64
	err := r.pool.QueryRowContext(ctx, `SELECT (SELECT COUNT(*)`+unfinishedCycleTasksSQL+`)
  FROM flow_cycles WHERE id = ? AND business_id = ?`, businessID, cycleID, cycleID, businessID).Scan(&total)
	if errors.Is(err, sql.ErrNoRows) {
		return nil, 0, domain.ErrCycleNotFound
	}
	if err != nil {
		logger.Ctx(ctx).Error("ListUnfinishedCycleTasks count failed", logger.Error(err))
		return nil, 0, err
	}
	rows, err := r.pool.QueryContext(ctx, `SELECT t.id, t.title, COALESCE(t.archived, FALSE),
       COALESCE((SELECT p.title FROM flow_tasks p WHERE p.id = t.parent_task_id AND p.business_id = t.business_id), '')`+
		unfinishedCycleTasksSQL+cycleTaskOrderSQL+` LIMIT ? OFFSET ?`, businessID, cycleID, limit, offset)
	if err != nil {
		logger.Ctx(ctx).Error("ListUnfinishedCycleTasks failed", logger.Error(err))
		return nil, 0, err
	}
	defer func() { _ = rows.Close() }()
	var tasks []domain.UnfinishedCycleTask
	for rows.Next() {
		var task domain.UnfinishedCycleTask
		if err := rows.Scan(&task.TaskID, &task.Title, &task.Archived, &task.ParentTitle); err != nil {
			return nil, 0, err
		}
		tasks = append(tasks, task)
	}
	return tasks, total, rows.Err()
}

// CompleteCycle closes a cycle and settles each unfinished task by its
// decision. It refuses with a CycleUndecidedError when one has none. The close,
// every task change with its History line and the carry-over records commit
// together or not at all.
func (r *Repository) CompleteCycle(ctx context.Context, in domain.CompleteCycleInput) ([]domain.CompletedCycleTask, error) {
	var settled []domain.CompletedCycleTask
	err := r.inCycleTx(ctx, "CompleteCycle", func(tx *sql.Tx) error {
		cycle, err := lockCycle(ctx, tx, in.BusinessID, in.ID)
		if err != nil {
			return err
		}
		if cycle.Status == domain.CycleStatusCompleted {
			return domain.ErrCycleCompleted
		}
		unfinished, err := lockUnfinishedCycleTasks(ctx, tx, in.BusinessID, cycle.ID)
		if err != nil {
			return err
		}
		plan, err := planCycleCompletion(unfinished, in.Decisions)
		if err != nil {
			return err
		}
		before := make(map[int64]domain.Task, len(unfinished))
		for _, task := range unfinished {
			before[task.ID] = task
		}
		for _, item := range plan {
			if err := settleCycleTask(ctx, tx, in, cycle, item); err != nil {
				return err
			}
			if err := r.logSettledTask(ctx, tx, in, cycle, item, before[item.TaskID]); err != nil {
				return err
			}
		}
		settled = plan
		_, err = tx.ExecContext(ctx,
			"UPDATE flow_cycles SET status = 'completed', completed_at = NOW() WHERE id = ? AND business_id = ?",
			cycle.ID, in.BusinessID)
		return err
	})
	if err != nil {
		return nil, err
	}
	return settled, nil
}

// lockUnfinishedCycleTasks reads the tasks to settle as they are now. It must
// be a locking read: the transaction's snapshot is older than the project lock,
// so a plain read misses a task added while this call waited for that lock.
func lockUnfinishedCycleTasks(ctx context.Context, tx *sql.Tx, businessID, cycleID int64) ([]domain.Task, error) {
	rows, err := tx.QueryContext(ctx, taskStatusColumnsSQL+unfinishedCycleTasksSQL+cycleTaskOrderSQL+" FOR UPDATE OF ct, t",
		businessID, cycleID)
	if err != nil {
		return nil, err
	}
	defer func() { _ = rows.Close() }()
	var tasks []domain.Task
	for rows.Next() {
		task, err := scanTaskStatus(rows)
		if err != nil {
			return nil, err
		}
		tasks = append(tasks, task)
	}
	return tasks, rows.Err()
}

// taskStatusColumnsSQL reads what domain.StatusChange compares, from a task (t)
// with its status joined as fs.
const taskStatusColumnsSQL = `SELECT t.id, COALESCE(t.status, 'todo'), t.status_id, COALESCE(fs.name, '')`

func scanTaskStatus(row interface{ Scan(dest ...any) error }) (domain.Task, error) {
	var task domain.Task
	var statusID sql.NullInt64
	err := row.Scan(&task.ID, &task.Status, &statusID, &task.StatusName)
	if statusID.Valid {
		task.StatusID = &statusID.Int64
	}
	return task, err
}

// planCycleCompletion pairs every unfinished task with its decision, and refuses
// when one has none. Moves and cancels keep rank order; backlog tasks come last
// and reversed, because each is placed at the top of the backlog and the last
// one placed ends up first.
func planCycleCompletion(unfinished []domain.Task, decisions []domain.CycleTaskDecision) ([]domain.CompletedCycleTask, error) {
	open := make(map[int64]bool, len(unfinished))
	for _, task := range unfinished {
		open[task.ID] = true
	}
	chosen := make(map[int64]domain.CycleTaskDecision, len(decisions))
	for _, d := range decisions {
		if !open[d.TaskID] {
			return nil, &domain.CycleDecisionError{TaskID: d.TaskID, Reason: "the task is not an unfinished task of this cycle", Outdated: true}
		}
		if _, dup := chosen[d.TaskID]; dup {
			return nil, &domain.CycleDecisionError{TaskID: d.TaskID, Reason: "the task has more than one decision"}
		}
		switch d.Decision {
		case domain.CycleDecisionBacklog, domain.CycleDecisionCancel:
			d.ToCycleID = 0
		case domain.CycleDecisionMove:
			if d.ToCycleID <= 0 {
				return nil, &domain.CycleDecisionError{TaskID: d.TaskID, Reason: "a move decision needs to_cycle_id"}
			}
		default:
			return nil, &domain.CycleDecisionError{TaskID: d.TaskID, Reason: "decision must be move, backlog or cancel"}
		}
		chosen[d.TaskID] = d
	}

	if missing := len(unfinished) - len(chosen); missing > 0 {
		return nil, &domain.CycleUndecidedError{Missing: missing}
	}

	plan := make([]domain.CompletedCycleTask, 0, len(unfinished))
	var toBacklog []domain.CompletedCycleTask
	for _, task := range unfinished {
		d := chosen[task.ID]
		item := domain.CompletedCycleTask{TaskID: task.ID, Decision: d.Decision, ToCycleID: d.ToCycleID, PreviousStatus: task.Status}
		if item.Decision == domain.CycleDecisionBacklog {
			toBacklog = append(toBacklog, item)
			continue
		}
		plan = append(plan, item)
	}
	for i := len(toBacklog) - 1; i >= 0; i-- {
		plan = append(plan, toBacklog[i])
	}
	return plan, nil
}

func settleCycleTask(ctx context.Context, tx *sql.Tx, in domain.CompleteCycleInput, cycle cycleRow, item domain.CompletedCycleTask) error {
	spot := placement{BusinessID: in.BusinessID, ProjectID: cycle.ProjectID, TaskID: item.TaskID}
	var toCycle sql.NullInt64
	switch item.Decision {
	case domain.CycleDecisionMove:
		if err := requireCarryOverTarget(ctx, tx, in.BusinessID, cycle, item); err != nil {
			return err
		}
		spot.CycleID = item.ToCycleID
		toCycle = sql.NullInt64{Int64: item.ToCycleID, Valid: true}
		if _, err := placeTask(ctx, tx, spot); err != nil {
			return err
		}
	case domain.CycleDecisionCancel:
		// The task stays in the cycle it was cancelled in.
		if _, err := tx.ExecContext(ctx,
			"UPDATE flow_tasks SET status = 'cancelled', completed_at = NULL WHERE id = ? AND business_id = ?",
			item.TaskID, in.BusinessID); err != nil {
			return err
		}
		if err := syncTaskFromLegacy(ctx, tx, item.TaskID); err != nil {
			return err
		}
	default:
		if _, err := placeTask(ctx, tx, spot); err != nil {
			return err
		}
	}
	_, err := tx.ExecContext(ctx, `INSERT INTO flow_cycle_carryovers
(business_id, cycle_id, task_id, to_cycle_id, decision, created_by) VALUES (?, ?, ?, ?, ?, ?)`,
		in.BusinessID, cycle.ID, item.TaskID, toCycle, item.Decision, in.ActorID)
	return err
}

// logSettledTask writes the task's History line: a status line for a cancelled
// task, as cancelling it by hand does, and otherwise the cycle it left and the
// one it went to, which is empty for the backlog. Like statuses, cycles are
// recorded by their name at the time.
func (r *Repository) logSettledTask(ctx context.Context, tx *sql.Tx, in domain.CompleteCycleInput, cycle cycleRow, item domain.CompletedCycleTask, before domain.Task) error {
	action, from, to := "cycle_changed", cycle.Name, ""
	switch item.Decision {
	case domain.CycleDecisionCancel:
		after, err := scanTaskStatus(tx.QueryRowContext(ctx, taskStatusColumnsSQL+`
  FROM flow_tasks t
  LEFT JOIN flow_statuses fs ON fs.id = t.status_id AND fs.project_id = t.project_id
 WHERE t.id = ? AND t.business_id = ?`, item.TaskID, in.BusinessID))
		if err != nil {
			return err
		}
		var changed bool
		action = "status_changed"
		if from, to, changed = domain.StatusChange(before, after); !changed {
			return nil
		}
	case domain.CycleDecisionMove:
		if err := tx.QueryRowContext(ctx, "SELECT name FROM flow_cycles WHERE id = ? AND business_id = ?",
			item.ToCycleID, in.BusinessID).Scan(&to); err != nil {
			return err
		}
	}
	return r.queries.WithTx(tx).LogActivity(ctx, sqlc.LogActivityParams{
		TaskID: item.TaskID, UserID: in.ActorID, Action: action,
		OldValue: sql.NullString{String: from, Valid: from != ""},
		NewValue: sql.NullString{String: to, Valid: to != ""},
	})
}

func requireCarryOverTarget(ctx context.Context, tx *sql.Tx, businessID int64, cycle cycleRow, item domain.CompletedCycleTask) error {
	if item.ToCycleID == cycle.ID {
		return &domain.CycleDecisionError{TaskID: item.TaskID, Reason: "a task cannot be moved to the cycle being completed"}
	}
	err := requireOpenCycle(ctx, tx, businessID, item.ToCycleID, cycle.ProjectID)
	switch {
	case errors.Is(err, domain.ErrCycleNotFound):
		return &domain.CycleDecisionError{TaskID: item.TaskID, Reason: "the target cycle is not a cycle of this project", Outdated: true}
	case errors.Is(err, domain.ErrCycleCompleted):
		return &domain.CycleDecisionError{TaskID: item.TaskID, Reason: "the target cycle is completed", Outdated: true}
	}
	return err
}
