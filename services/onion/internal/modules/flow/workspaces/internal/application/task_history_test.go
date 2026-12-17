package application_test

import (
	"errors"
	"fmt"
	"reflect"
	"testing"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/testsupport"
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

// in returns the fixture reporting on a subtest.
func (f *relationFixture) in(t *testing.T) *relationFixture {
	sub := *f
	sub.t = t
	return &sub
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
	// The default statuses are filled in on the first read of an empty project.
	f.statuses(projectID)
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

// statusWrites is every path that puts a task on a status someone picked: the
// panel (also the List cell and the done tick), the board with and without a
// card order, and a task edit that sends the column.
func (f *relationFixture) statusWrites() map[string]func(taskID int64, status domain.Status) error {
	return map[string]func(taskID int64, status domain.Status) error{
		"panel": func(taskID int64, status domain.Status) error {
			_, err := f.svc.SetTaskStatus(f.ctx, taskID, status.ID, relationOwner, testutil.BusinessID)
			return err
		},
		"board": func(taskID int64, status domain.Status) error {
			return f.svc.MoveTaskToColumn(f.ctx, taskID, status.ID, relationOwner)
		},
		"ordered board": func(taskID int64, status domain.Status) error {
			return f.svc.MoveTaskToColumnOrdered(f.ctx, taskID, status.ID, relationOwner, []int64{taskID})
		},
		"task edit": func(taskID int64, status domain.Status) error {
			return f.svc.UpdateTask(f.ctx, domain.UpdateTaskInput{
				ID: taskID, BusinessID: testutil.BusinessID, SectionID: &status.ID,
			}, relationOwner)
		},
	}
}

// Every path writes one line per change of status, with the names people see,
// also between two statuses that share a built-in one. Setting the status a
// task already has succeeds and writes nothing.
func TestTaskHistory_EveryPathRecordsEachChange(t *testing.T) {
	f := newRelationFixture(t)
	projectID := f.project(testutil.BusinessID, "History paths")
	statuses := f.statuses(projectID)
	inQA := f.customStatus(projectID, "In QA", domain.StatusBucketActive, domain.TaskStatusInProgress)
	ready := f.customStatus(projectID, "Ready to ship", domain.StatusBucketActive, domain.TaskStatusInProgress)

	for name, write := range f.statusWrites() {
		t.Run(name, func(t *testing.T) {
			f := f.in(t)
			taskID := f.task(projectID, testutil.BusinessID, 0, name)
			for _, status := range []domain.Status{
				statuses[domain.TaskStatusInProgress], inQA, ready, ready,
				statuses[domain.TaskStatusDone], statuses[domain.TaskStatusDone],
			} {
				if err := write(taskID, status); err != nil {
					t.Fatalf("%s to %s: %v", name, status.Name, err)
				}
			}
			f.wantHistory(taskID,
				statusLine("To Do", "In Progress"),
				statusLine("In Progress", "In QA"),
				statusLine("In QA", "Ready to ship"),
				statusLine("Ready to ship", "Done"),
			)
		})
	}
}

// Clearing a custom status puts the task back on the built-in one, which is a
// change; clearing again is not.
func TestTaskHistory_ClearedStatusRecordsTheMove(t *testing.T) {
	f := newRelationFixture(t)
	projectID := f.project(testutil.BusinessID, "History clear")
	inQA := f.customStatus(projectID, "In QA", domain.StatusBucketActive, domain.TaskStatusInProgress)
	taskID := f.task(projectID, testutil.BusinessID, 0, "cleared")
	for _, statusID := range []int64{inQA.ID, 0, 0} {
		if _, err := f.svc.SetTaskStatus(f.ctx, taskID, statusID, relationOwner, testutil.BusinessID); err != nil {
			t.Fatalf("SetTaskStatus(%d): %v", statusID, err)
		}
	}
	f.wantHistory(taskID, statusLine("To Do", "In QA"), statusLine("In QA", "In Progress"))
}

// A bulk change and closing a duplicate send a built-in status; so does a task
// edit from an older client. The project decides which of its statuses that is.
func TestTaskHistory_BuiltInStatusWritesUseTheNamesPeopleSee(t *testing.T) {
	f := newRelationFixture(t)
	projectID := f.project(testutil.BusinessID, "History built-in")
	inQA := f.customStatus(projectID, "In QA", domain.StatusBucketActive, domain.TaskStatusInProgress)
	writes := map[string]func(taskID int64, status string) error{
		"bulk change": func(taskID int64, status string) error {
			return f.svc.UpdateTaskStatus(f.ctx, domain.UpdateTaskStatusInput{
				ID: taskID, OwnerID: relationOwner, BusinessID: testutil.BusinessID, Status: status,
			}, relationOwner)
		},
		"task edit": func(taskID int64, status string) error {
			return f.svc.UpdateTask(f.ctx, domain.UpdateTaskInput{
				ID: taskID, BusinessID: testutil.BusinessID, Status: status,
			}, relationOwner)
		},
	}
	for name, write := range writes {
		t.Run(name, func(t *testing.T) {
			f := f.in(t)
			taskID := f.task(projectID, testutil.BusinessID, 0, name)
			if err := f.repo.SetTaskStatusID(f.ctx, taskID, testutil.BusinessID, inQA.ID, inQA.LegacyStatus); err != nil {
				t.Fatalf("SetTaskStatusID: %v", err)
			}
			// In progress is what In QA already is, so the task stays on it.
			for _, status := range []string{domain.TaskStatusInProgress, domain.TaskStatusCancelled, domain.TaskStatusCancelled} {
				if err := write(taskID, status); err != nil {
					t.Fatalf("%s to %s: %v", name, status, err)
				}
			}
			f.wantHistory(taskID, statusLine("In QA", "Cancelled"))
		})
	}
}

// A line keeps the names of the moment it was written.
func TestTaskHistory_RenamingAStatusLeavesItsLines(t *testing.T) {
	f := newRelationFixture(t)
	projectID := f.project(testutil.BusinessID, "History rename")
	inQA := f.customStatus(projectID, "In QA", domain.StatusBucketActive, domain.TaskStatusInProgress)
	ready := f.customStatus(projectID, "Ready to ship", domain.StatusBucketActive, domain.TaskStatusInProgress)
	taskID := f.task(projectID, testutil.BusinessID, 0, "renamed later")
	for _, status := range []domain.Status{inQA, ready} {
		if _, err := f.svc.SetTaskStatus(f.ctx, taskID, status.ID, relationOwner, testutil.BusinessID); err != nil {
			t.Fatalf("SetTaskStatus(%s): %v", status.Name, err)
		}
	}
	if _, err := f.repo.UpdateStatus(f.ctx, inQA.ID, testutil.BusinessID, projectID, domain.StatusInput{
		ProjectID: projectID, Name: "Testing", Bucket: inQA.Bucket, LegacyStatus: inQA.LegacyStatus, Color: inQA.Color,
	}); err != nil {
		t.Fatalf("UpdateStatus: %v", err)
	}
	if _, err := f.svc.SetTaskStatus(f.ctx, taskID, inQA.ID, relationOwner, testutil.BusinessID); err != nil {
		t.Fatalf("SetTaskStatus(Testing): %v", err)
	}
	f.wantHistory(taskID,
		statusLine("To Do", "In QA"),
		statusLine("In QA", "Ready to ship"),
		statusLine("Ready to ship", "Testing"),
	)
}

// Followers hear about a change of built-in status only, as before: a move
// between two statuses of the same kind is in History but sends nothing.
func TestTaskHistory_SameKindMoveSendsNoNotice(t *testing.T) {
	f := newRelationFixture(t)
	projectID := f.project(testutil.BusinessID, "History notices")
	inQA := f.customStatus(projectID, "In QA", domain.StatusBucketActive, domain.TaskStatusInProgress)
	ready := f.customStatus(projectID, "Ready to ship", domain.StatusBucketActive, domain.TaskStatusInProgress)
	const event = "flow.task.status_changed"
	if err := testsupport.NewNotificationStore(f.db).SetInApp(f.ctx, testutil.BusinessID, relationAssignee, event, true); err != nil {
		t.Fatalf("SetInApp: %v", err)
	}
	t.Cleanup(func() {
		_, _ = f.db.ExecContext(f.ctx,
			"DELETE FROM hub_notification_preferences WHERE business_id = ? AND user_id = ? AND event_type = ?",
			testutil.BusinessID, relationAssignee, event)
	})
	notices := func(taskID int64) (count int) {
		t.Helper()
		if err := f.db.QueryRowContext(f.ctx,
			"SELECT COUNT(*) FROM hub_notifications WHERE app = 'flow' AND subject_type = 'task' AND subject_id = ? AND event_type = ?",
			taskID, event).Scan(&count); err != nil {
			t.Fatalf("count notices: %v", err)
		}
		return count
	}
	for name, write := range f.statusWrites() {
		t.Run(name, func(t *testing.T) {
			f := f.in(t)
			taskID := f.task(projectID, testutil.BusinessID, relationAssignee, name)
			if _, err := f.svc.SetTaskStatus(f.ctx, taskID, inQA.ID, relationOwner, testutil.BusinessID); err != nil {
				t.Fatalf("SetTaskStatus: %v", err)
			}
			before := notices(taskID)
			if before == 0 {
				t.Fatal("a change of kind sent no notice")
			}
			// Read, so a second notice could not fold into an unread one.
			if _, err := f.db.ExecContext(f.ctx,
				"DELETE FROM hub_notifications WHERE app = 'flow' AND subject_type = 'task' AND subject_id = ?", taskID); err != nil {
				t.Fatalf("clear notices: %v", err)
			}
			if err := write(taskID, ready); err != nil {
				t.Fatalf("write: %v", err)
			}
			if got := notices(taskID); got != 0 {
				t.Fatalf("notices after a move of the same kind = %d, want 0", got)
			}
		})
	}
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
	if err := f.svc.UpdateTaskStatus(f.ctx, domain.UpdateTaskStatusInput{
		ID: foreign, OwnerID: relationOwner, BusinessID: testutil.BusinessID, Status: domain.TaskStatusDone,
	}, relationOwner); err != nil {
		t.Logf("UpdateTaskStatus from another business: %v", err)
	}
	if err := f.repo.SetTaskStatusID(f.ctx, mine, testutil.OtherBusinessID, done.ID, done.LegacyStatus); !errors.Is(err, domain.ErrStatusNotFound) {
		t.Fatalf("write from another business = %v, want ErrStatusNotFound", err)
	}
	if err := f.repo.MoveTaskToColumn(f.ctx, mine, done.ID, relationOwner+900000); !errors.Is(err, domain.ErrUnauthorized) {
		t.Fatalf("move by a stranger = %v, want ErrUnauthorized", err)
	}
	f.wantHistory(mine)
	f.wantHistory(foreign)
}

// Deleting a status moves its tasks, which is a status change for each of them
// and for no other task.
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

	if _, err := f.svc.DeleteProjectStatus(f.ctx, checking.ID, waiting.ID, relationOwner, testutil.BusinessID); err != nil {
		t.Fatalf("delete Checking: %v", err)
	}
	// Both map to In progress; the line still names the status that is gone.
	f.wantHistory(moved, statusLine("Checking", "Waiting"))

	if _, err := f.svc.DeleteProjectStatus(f.ctx, waiting.ID, statuses[domain.TaskStatusBacklog].ID, relationOwner, testutil.BusinessID); err != nil {
		t.Fatalf("delete Waiting: %v", err)
	}
	f.wantHistory(moved, statusLine("Checking", "Waiting"), statusLine("Waiting", "Backlog"))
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
	f.wantHistory(taskID, statusLine("To Do", "In Progress"), statusLine("In Progress", "Done"), statusLine("Done", "To Do"))
}
