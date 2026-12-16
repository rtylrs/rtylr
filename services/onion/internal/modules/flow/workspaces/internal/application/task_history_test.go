package application_test

import (
	"errors"
	"fmt"
	"reflect"
	"testing"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/testutil"
)

// history returns a task's activity, oldest first, as "user action old -> new".
func (f *relationFixture) history(taskID int64) []string {
	f.t.Helper()
	activity, err := f.repo.GetActivityByTask(f.ctx, taskID, 100)
	if err != nil {
		f.t.Fatalf("GetActivityByTask(%d): %v", taskID, err)
	}
	// Newest first, also for lines written within the same second.
	lines := make([]string, len(activity))
	for i, a := range activity {
		lines[len(activity)-1-i] = fmt.Sprintf("%d %s %s -> %s", a.UserID, a.Action, a.OldValue, a.NewValue)
	}
	return lines
}

func (f *relationFixture) wantHistory(taskID int64, want ...string) {
	f.t.Helper()
	got := f.history(taskID)
	if len(got) == 0 && len(want) == 0 {
		return
	}
	if !reflect.DeepEqual(got, want) {
		f.t.Fatalf("history of task %d = %q, want %q", taskID, got, want)
	}
}

func (f *relationFixture) statuses(projectID int64) map[string]domain.Status {
	f.t.Helper()
	list, err := f.svc.ListProjectStatuses(f.ctx, projectID, relationOwner, testutil.BusinessID)
	if err != nil {
		f.t.Fatalf("ListProjectStatuses: %v", err)
	}
	byLegacy := make(map[string]domain.Status, len(list))
	for _, status := range list {
		if _, seen := byLegacy[status.LegacyStatus]; !seen {
			byLegacy[status.LegacyStatus] = status
		}
	}
	return byLegacy
}

func (f *relationFixture) customStatus(projectID int64, name, bucket, legacy string) domain.Status {
	f.t.Helper()
	status, err := f.repo.CreateStatus(f.ctx, testutil.BusinessID, relationOwner, domain.StatusInput{
		ProjectID: projectID, Name: name, Bucket: bucket, LegacyStatus: legacy, Color: domain.DefaultStatusColor,
	})
	if err != nil {
		f.t.Fatalf("CreateStatus(%s): %v", name, err)
	}
	return status
}

func statusLine(from, to string) string {
	return fmt.Sprintf("%d status_changed %s -> %s", relationOwner, from, to)
}

// The task panel and the board write the same lines for the same moves: one
// per change of status, none when the status stays the same.
func TestTaskHistory_PanelStatusMatchesTheBoard(t *testing.T) {
	f := newRelationFixture(t)
	projectID := f.project(testutil.BusinessID, "History panel")
	statuses := f.statuses(projectID)
	waiting := f.customStatus(projectID, "Waiting on supplier", domain.StatusBucketActive, domain.TaskStatusInProgress)
	panel := f.task(projectID, testutil.BusinessID, 0, "set from the panel")
	board := f.task(projectID, testutil.BusinessID, 0, "dragged on the board")

	for _, status := range []domain.Status{
		statuses[domain.TaskStatusInProgress],
		waiting,
		statuses[domain.TaskStatusDone],
		statuses[domain.TaskStatusTodo],
	} {
		if _, err := f.svc.SetTaskStatus(f.ctx, panel, status.ID, relationOwner, testutil.BusinessID); err != nil {
			t.Fatalf("SetTaskStatus(%s): %v", status.Name, err)
		}
		if err := f.svc.MoveTaskToColumn(f.ctx, board, status.ID, relationOwner); err != nil {
			t.Fatalf("MoveTaskToColumn(%s): %v", status.Name, err)
		}
	}
	// Setting the status the task already has writes no line. The answer is left
	// out of it: both paths can refuse a write that touches no row.
	_, _ = f.svc.SetTaskStatus(f.ctx, panel, statuses[domain.TaskStatusTodo].ID, relationOwner, testutil.BusinessID)
	_ = f.svc.MoveTaskToColumn(f.ctx, board, statuses[domain.TaskStatusTodo].ID, relationOwner)
	// Clearing the status keeps the task where it is, so there is nothing to log.
	if _, err := f.svc.SetTaskStatus(f.ctx, panel, 0, relationOwner, testutil.BusinessID); err != nil {
		t.Fatalf("clear status: %v", err)
	}

	want := []string{
		statusLine("todo", "in_progress"),
		statusLine("in_progress", "done"),
		statusLine("done", "todo"),
	}
	f.wantHistory(board, want...)
	f.wantHistory(panel, want...)
}

func TestTaskHistory_RefusedPanelStatusLeavesNoLine(t *testing.T) {
	f := newRelationFixture(t)
	projectID := f.project(testutil.BusinessID, "History refused")
	foreignProjectID := f.project(testutil.OtherBusinessID, "History refused foreign")
	done := f.statuses(projectID)[domain.TaskStatusDone]
	mine := f.task(projectID, testutil.BusinessID, 0, "mine")
	foreign := f.task(foreignProjectID, testutil.OtherBusinessID, 0, "foreign")

	if _, err := f.svc.SetTaskStatus(f.ctx, foreign, done.ID, relationOwner, testutil.BusinessID); err == nil {
		t.Fatal("a status of one business was set on a task of another")
	}
	if _, err := f.svc.SetTaskStatus(f.ctx, mine, done.ID, relationOwner, testutil.OtherBusinessID); err == nil {
		t.Fatal("a status was set from another business")
	}
	f.wantHistory(mine)
	f.wantHistory(foreign)
}

// Deleting a status moves its tasks, which is a status change for each task
// whose status really differs afterwards.
func TestTaskHistory_DeletedStatusRecordsTheMove(t *testing.T) {
	f := newRelationFixture(t)
	projectID := f.project(testutil.BusinessID, "History delete status")
	foreignProjectID := f.project(testutil.OtherBusinessID, "History delete status foreign")
	statuses := f.statuses(projectID)
	checking := f.customStatus(projectID, "Checking", domain.StatusBucketActive, domain.TaskStatusInProgress)
	waiting := f.customStatus(projectID, "Waiting", domain.StatusBucketActive, domain.TaskStatusInProgress)
	moved := f.task(projectID, testutil.BusinessID, 0, "moved")
	elsewhere := f.task(projectID, testutil.BusinessID, 0, "on another status")
	foreign := f.task(foreignProjectID, testutil.OtherBusinessID, 0, "foreign")
	if err := f.repo.SetTaskStatusID(f.ctx, moved, testutil.BusinessID, checking.ID, checking.LegacyStatus); err != nil {
		t.Fatalf("SetTaskStatusID: %v", err)
	}

	if _, err := f.svc.DeleteProjectStatus(f.ctx, checking.ID, 0, relationOwner, testutil.BusinessID); !errors.Is(err, domain.ErrStatusInUse) {
		t.Fatalf("delete without a target = %v, want ErrStatusInUse", err)
	}
	f.wantHistory(moved)

	// Both statuses read In progress, so this move is not a change of status.
	if _, err := f.svc.DeleteProjectStatus(f.ctx, checking.ID, waiting.ID, relationOwner, testutil.BusinessID); err != nil {
		t.Fatalf("delete Checking: %v", err)
	}
	f.wantHistory(moved)

	if _, err := f.svc.DeleteProjectStatus(f.ctx, waiting.ID, statuses[domain.TaskStatusBacklog].ID, relationOwner, testutil.BusinessID); err != nil {
		t.Fatalf("delete Waiting: %v", err)
	}
	f.wantHistory(moved, statusLine("in_progress", "backlog"))
	f.wantHistory(elsewhere)
	f.wantHistory(foreign)
}

// A relation is logged on both tasks, each from its own side, by key only: the
// reader of one task may not be able to open the other.
func TestTaskHistory_RelationsAreLoggedOnBothTasks(t *testing.T) {
	f := newRelationFixture(t)
	projectID := f.project(testutil.BusinessID, "History relations")
	a := f.task(projectID, testutil.BusinessID, 0, "A")
	b := f.task(projectID, testutil.BusinessID, 0, "B")

	relationID := f.relate(a, b, domain.RelationBlocks, domain.RelationInward)
	added := func(key string, other int64) string {
		return fmt.Sprintf("%d relation_added  -> %s T-%d", relationOwner, key, other)
	}
	removed := func(key string, other int64) string {
		return fmt.Sprintf("%d relation_removed %s T-%d -> ", relationOwner, key, other)
	}
	f.wantHistory(a, added("blocked_by", b))
	f.wantHistory(b, added("blocks", a))

	// Refused and repeated writes change nothing, so they log nothing.
	if _, err := f.svc.AddTaskRelation(f.ctx, a, b, relationOwner, testutil.BusinessID, domain.RelationBlocks, domain.RelationInward); !errors.Is(err, domain.ErrRelationExists) {
		t.Fatalf("repeat = %v, want ErrRelationExists", err)
	}
	if _, err := f.svc.AddTaskRelation(f.ctx, a, b, relationOwner, testutil.BusinessID, domain.RelationBlocks, ""); !errors.Is(err, domain.ErrRelationCycle) {
		t.Fatalf("cycle = %v, want ErrRelationCycle", err)
	}
	if _, err := f.svc.RemoveTaskRelation(f.ctx, a, relationID, relationOwner, testutil.OtherBusinessID); !errors.Is(err, domain.ErrRelationNotFound) {
		t.Fatalf("remove from another business = %v, want ErrRelationNotFound", err)
	}
	f.wantHistory(a, added("blocked_by", b))
	f.wantHistory(b, added("blocks", a))

	if _, err := f.svc.RemoveTaskRelation(f.ctx, b, relationID, relationOwner, testutil.BusinessID); err != nil {
		t.Fatalf("RemoveTaskRelation: %v", err)
	}
	f.wantHistory(a, added("blocked_by", b), removed("blocked_by", b))
	f.wantHistory(b, added("blocks", a), removed("blocks", a))
}

// created_at holds whole seconds, so lines written together need the id to
// come back in the order they happened.
func TestTaskHistory_LinesOfTheSameSecondKeepTheirOrder(t *testing.T) {
	f := newRelationFixture(t)
	projectID := f.project(testutil.BusinessID, "History order")
	statuses := f.statuses(projectID)
	taskID := f.task(projectID, testutil.BusinessID, 0, "quick changes")
	for _, legacy := range []string{domain.TaskStatusInProgress, domain.TaskStatusDone, domain.TaskStatusTodo} {
		if _, err := f.svc.SetTaskStatus(f.ctx, taskID, statuses[legacy].ID, relationOwner, testutil.BusinessID); err != nil {
			t.Fatalf("SetTaskStatus(%s): %v", legacy, err)
		}
	}
	if _, err := f.db.ExecContext(f.ctx, "UPDATE flow_task_activity SET created_at = '2026-12-01 10:00:00' WHERE task_id = ?", taskID); err != nil {
		t.Fatalf("pin created_at: %v", err)
	}
	f.wantHistory(taskID, statusLine("todo", "in_progress"), statusLine("in_progress", "done"), statusLine("done", "todo"))
}
