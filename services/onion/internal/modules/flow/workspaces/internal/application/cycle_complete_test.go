package application

import (
	"errors"
	"fmt"
	"reflect"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
)

// snapshot is everything completing a cycle may write, to show that a refusal
// wrote none of it.
func (f planningFixture) snapshot(t *testing.T) []string {
	t.Helper()
	rows, err := f.db.Query(`
SELECT CONCAT_WS('|', 'cycle', id, status, completed_at) FROM flow_cycles WHERE business_id = ?
UNION ALL
SELECT CONCAT_WS('|', 'member', ct.cycle_id, ct.task_id, ct.sort_rank) FROM flow_cycle_tasks ct
  JOIN flow_cycles cy ON cy.id = ct.cycle_id WHERE cy.business_id = ?
UNION ALL
SELECT CONCAT_WS('|', 'task', id, status, status_id, COALESCE(backlog_rank, 'none')) FROM flow_tasks WHERE business_id = ?
UNION ALL
SELECT CONCAT_WS('|', 'carry', cycle_id, task_id, decision) FROM flow_cycle_carryovers WHERE business_id = ?
UNION ALL
SELECT CONCAT_WS('|', 'history', act.task_id, act.action, act.old_value, act.new_value) FROM flow_task_activity act
  JOIN flow_tasks t ON t.id = act.task_id WHERE t.business_id = ?
ORDER BY 1`, v2Business, v2Business, v2Business, v2Business, v2Business)
	if err != nil {
		t.Fatalf("snapshot: %v", err)
	}
	defer func() { _ = rows.Close() }()
	var out []string
	for rows.Next() {
		var line string
		if err := rows.Scan(&line); err != nil {
			t.Fatalf("snapshot scan: %v", err)
		}
		out = append(out, line)
	}
	if err := rows.Err(); err != nil {
		t.Fatalf("snapshot rows: %v", err)
	}
	return out
}

func (f planningFixture) subtask(t *testing.T, title string, parentID int64) int64 {
	t.Helper()
	task, err := f.svc.CreateTask(f.ctx, domain.TaskInput{
		ProjectID: f.project.ID, BusinessID: v2Business, OwnerID: v2UserA, ReporterID: v2UserA,
		Title: title, ParentTaskID: &parentID,
	})
	if err != nil {
		t.Fatalf("CreateTask(%s): %v", title, err)
	}
	return task.ID
}

func (f planningFixture) start(t *testing.T, cycleID int64) {
	t.Helper()
	if _, err := f.svc.StartCycle(f.ctx, domain.StartCycleInput{ID: cycleID, BusinessID: v2Business}); err != nil {
		t.Fatalf("StartCycle: %v", err)
	}
}

func (f planningFixture) complete(cycleID int64, decisions ...domain.CycleTaskDecision) (domain.Cycle, error) {
	return f.svc.CompleteCycle(f.ctx, domain.CompleteCycleInput{
		ID: cycleID, BusinessID: v2Business, ActorID: v2UserA, Decisions: decisions,
	})
}

func wantUndecided(t *testing.T, err error, missing int) {
	t.Helper()
	var undecided *domain.CycleUndecidedError
	if !errors.As(err, &undecided) {
		t.Fatalf("err = %v, want a CycleUndecidedError", err)
	}
	if undecided.Missing != missing {
		t.Fatalf("missing = %d, want %d", undecided.Missing, missing)
	}
}

// cycleHistory returns a task's status and cycle lines, oldest first.
func (f planningFixture) cycleHistory(t *testing.T, taskID int64) []string {
	t.Helper()
	rows, err := f.db.Query(`SELECT user_id, action, COALESCE(old_value, ''), COALESCE(new_value, '')
  FROM flow_task_activity WHERE task_id = ? AND action IN ('status_changed', 'cycle_changed') ORDER BY id`, taskID)
	if err != nil {
		t.Fatalf("history: %v", err)
	}
	defer func() { _ = rows.Close() }()
	lines := []string{}
	for rows.Next() {
		var userID int64
		var action, from, to string
		if err := rows.Scan(&userID, &action, &from, &to); err != nil {
			t.Fatalf("history scan: %v", err)
		}
		lines = append(lines, fmt.Sprintf("%d %s %s -> %s", userID, action, from, to))
	}
	if err := rows.Err(); err != nil {
		t.Fatalf("history rows: %v", err)
	}
	return lines
}

func TestCompleteCycleRefusesWhileATaskHasNoDecision(t *testing.T) {
	f := newPlanningFixture(t)
	sprint := f.cycle(t, "Sprint 1", "2026-12-07", "2026-12-18")
	next := f.cycle(t, "Sprint 2", "2026-12-21", "2027-01-01")
	carry := f.task(t, "carry", nil, 60)
	cancel := f.task(t, "cancel", nil, 30)
	back := f.task(t, "back", nil, 0)
	done := f.task(t, "done", nil, 0)
	for _, id := range []int64{carry, cancel, back, done} {
		f.move(t, id, sprint, 0, 0)
	}
	f.setStatus(t, done, domain.TaskStatusDone)
	f.start(t, sprint)

	before := f.snapshot(t)
	decided := []domain.CycleTaskDecision{
		{TaskID: carry, Decision: domain.CycleDecisionMove, ToCycleID: next},
		{TaskID: cancel, Decision: domain.CycleDecisionCancel},
	}
	_, err := f.complete(sprint, decided...)
	wantUndecided(t, err, 1)
	_, err = f.complete(sprint)
	wantUndecided(t, err, 3)
	if after := f.snapshot(t); !reflect.DeepEqual(after, before) {
		t.Fatalf("a refusal changed something:\nbefore %q\nafter  %q", before, after)
	}

	// Someone adds a task after the decisions were made.
	late := f.task(t, "late", nil, 0)
	f.move(t, late, sprint, 0, 0)
	decided = append(decided, domain.CycleTaskDecision{TaskID: back, Decision: domain.CycleDecisionBacklog})
	before = f.snapshot(t)
	_, err = f.complete(sprint, decided...)
	wantUndecided(t, err, 1)
	if after := f.snapshot(t); !reflect.DeepEqual(after, before) {
		t.Fatalf("a refusal changed something:\nbefore %q\nafter  %q", before, after)
	}

	decided = append(decided, domain.CycleTaskDecision{TaskID: late, Decision: domain.CycleDecisionBacklog})
	completed, err := f.complete(sprint, decided...)
	if err != nil {
		t.Fatalf("CompleteCycle with every decision: %v", err)
	}
	if completed.Status != domain.CycleStatusCompleted {
		t.Fatalf("status = %q, want completed", completed.Status)
	}
	if got := f.order(t, 0, carry, cancel, back, done, late); !sameIDs(got, []int64{back, late}) {
		t.Fatalf("backlog = %v, want [back late]", got)
	}
	if got := f.order(t, next, carry, cancel, back, done, late); !sameIDs(got, []int64{carry}) {
		t.Fatalf("next cycle = %v, want [carry]", got)
	}
}

func TestCompleteCycleHistory(t *testing.T) {
	f := newPlanningFixture(t)
	sprint := f.cycle(t, "Sprint 1", "2026-12-07", "2026-12-18")
	next := f.cycle(t, "Sprint 2", "2026-12-21", "2027-01-01")
	carry := f.task(t, "carry", nil, 60)
	cancel := f.task(t, "cancel", nil, 30)
	back := f.task(t, "back", nil, 0)
	done := f.task(t, "done", nil, 0)
	for _, id := range []int64{carry, cancel, back, done} {
		f.move(t, id, sprint, 0, 0)
	}
	f.setStatus(t, done, domain.TaskStatusDone)
	doneLines := f.cycleHistory(t, done)
	f.start(t, sprint)
	if _, err := f.complete(sprint,
		domain.CycleTaskDecision{TaskID: carry, Decision: domain.CycleDecisionMove, ToCycleID: next},
		domain.CycleTaskDecision{TaskID: cancel, Decision: domain.CycleDecisionCancel},
		domain.CycleTaskDecision{TaskID: back, Decision: domain.CycleDecisionBacklog},
	); err != nil {
		t.Fatalf("CompleteCycle: %v", err)
	}

	// A cancel by hand writes the line the cancelled task must have.
	byHand := f.task(t, "by hand", nil, 0)
	f.setStatus(t, byHand, domain.TaskStatusCancelled)

	for _, tc := range []struct {
		name string
		task int64
		want []string
	}{
		{"moved", carry, []string{fmt.Sprintf("%d cycle_changed Sprint 1 -> Sprint 2", v2UserA)}},
		{"cancelled", cancel, f.cycleHistory(t, byHand)},
		{"back to the backlog", back, []string{fmt.Sprintf("%d cycle_changed Sprint 1 -> ", v2UserA)}},
		{"finished before", done, doneLines},
	} {
		if got := f.cycleHistory(t, tc.task); len(got) != 1 || !reflect.DeepEqual(got, tc.want) {
			t.Errorf("%s: history = %q, want %q", tc.name, got, tc.want)
		}
	}
}

func TestUnfinishedCycleTasksListsWhatCompletingAsksFor(t *testing.T) {
	f := newPlanningFixture(t)
	sprint := f.cycle(t, "Sprint 1", "2026-12-07", "2026-12-18")
	parent := f.task(t, "parent", nil, 0)
	child := f.subtask(t, "child", parent)
	archived := f.task(t, "archived", nil, 0)
	active := f.task(t, "active", nil, 0)
	done := f.task(t, "done", nil, 0)
	cancelled := f.task(t, "cancelled", nil, 0)
	for _, id := range []int64{child, archived, active, done, cancelled} {
		f.move(t, id, sprint, 0, 0)
	}
	f.setStatus(t, active, domain.TaskStatusInProgress)
	f.setStatus(t, done, domain.TaskStatusDone)
	f.setStatus(t, cancelled, domain.TaskStatusCancelled)
	f.archive(t, archived)

	want := []domain.UnfinishedCycleTask{
		{TaskID: child, Title: "child", ParentTitle: "parent"},
		{TaskID: archived, Title: "archived", Archived: true},
		{TaskID: active, Title: "active"},
	}
	got, total, err := f.svc.ListUnfinishedCycleTasks(f.ctx, v2Business, sprint, 50, 0)
	if err != nil || total != 3 || !reflect.DeepEqual(got, want) {
		t.Fatalf("unfinished = %+v (total %d, %v), want %+v", got, total, err, want)
	}
	page, total, err := f.svc.ListUnfinishedCycleTasks(f.ctx, v2Business, sprint, 2, 2)
	if err != nil || total != 3 || !reflect.DeepEqual(page, want[2:]) {
		t.Fatalf("second page = %+v (total %d, %v), want %+v", page, total, err, want[2:])
	}
	if _, _, err := f.svc.ListUnfinishedCycleTasks(f.ctx, v2Business+1, sprint, 50, 0); !errors.Is(err, domain.ErrCycleNotFound) {
		t.Fatalf("another business: err = %v, want ErrCycleNotFound", err)
	}

	f.start(t, sprint)
	_, err = f.complete(sprint)
	wantUndecided(t, err, 3)
	decisions := make([]domain.CycleTaskDecision, 0, len(got))
	for _, task := range got {
		decisions = append(decisions, domain.CycleTaskDecision{TaskID: task.TaskID, Decision: domain.CycleDecisionBacklog})
	}
	if _, err := f.complete(sprint, decisions...); err != nil {
		t.Fatalf("deciding on every listed task: %v", err)
	}
}

// A task that lands in the cycle while the completion waits for the project
// lock must be seen, although the completion's transaction began before it.
func TestCompleteCycleSeesATaskAddedWhileItWaits(t *testing.T) {
	f := newPlanningFixture(t)
	sprint := f.cycle(t, "Sprint 1", "2026-12-07", "2026-12-18")
	late := f.task(t, "late", nil, 0)
	f.start(t, sprint)

	tx, err := f.db.BeginTx(f.ctx, nil)
	if err != nil {
		t.Fatalf("BeginTx: %v", err)
	}
	defer func() { _ = tx.Rollback() }()
	var locked int64
	if err := tx.QueryRowContext(f.ctx, "SELECT id FROM flow_projects WHERE id = ? FOR UPDATE", f.project.ID).Scan(&locked); err != nil {
		t.Fatalf("lock project: %v", err)
	}
	result := make(chan error, 1)
	go func() {
		_, completeErr := f.complete(sprint)
		result <- completeErr
	}()
	select {
	case err := <-result:
		t.Fatalf("the completion did not wait for the project lock: %v", err)
	case <-time.After(500 * time.Millisecond):
	}
	if _, err := tx.ExecContext(f.ctx, "INSERT INTO flow_cycle_tasks (cycle_id, task_id, sort_rank) VALUES (?, ?, 1024)", sprint, late); err != nil {
		t.Fatalf("add task: %v", err)
	}
	if err := tx.Commit(); err != nil {
		t.Fatalf("commit: %v", err)
	}
	wantUndecided(t, <-result, 1)
}
