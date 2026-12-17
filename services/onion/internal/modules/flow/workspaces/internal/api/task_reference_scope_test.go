package api_test

import (
	"context"
	"encoding/json"
	"slices"
	"testing"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/api"
	flowlabelv1 "github.com/voxire/voxie/gen/go/flow/label/v1"
	flowlabelv2 "github.com/voxire/voxie/gen/go/flow/label/v2"
	flowtaskv1 "github.com/voxire/voxie/gen/go/flow/task/v1"
	flowtaskv2 "github.com/voxire/voxie/gen/go/flow/task/v2"
)

func (f *scopeFixture) taskLabels(t *testing.T) []int64 {
	t.Helper()
	var raw []byte
	if err := f.db.QueryRowContext(context.Background(), "SELECT COALESCE(labels, '[]') FROM flow_tasks WHERE id = ?", f.taskID).Scan(&raw); err != nil {
		t.Fatalf("read labels: %v", err)
	}
	var ids []int64
	if err := json.Unmarshal(raw, &ids); err != nil {
		t.Fatalf("labels %q: %v", raw, err)
	}
	return ids
}

// A task only takes labels of its own business, through every request that
// sets them. A label already on the task may stay, even one deleted since.
func TestTaskLabelsBelongToTheActiveBusiness(t *testing.T) {
	f := newScopeFixture(t).seed(t)
	scopeExec(t, f.db, `INSERT INTO flow_workspace_members (workspace_id, user_id, role) VALUES (?, ?, 'member')`, f.workspaceID, scopeMemberA)
	ctx := scopeCtx(scopeMemberA, scopeBusinessA)
	label := func(businessID int64, name string) int64 {
		id := scopeExec(t, f.db, "INSERT INTO flow_labels (business_id, workspace_id, name, color) VALUES (?, 0, ?, '#111111')", businessID, name)
		t.Cleanup(func() { _, _ = f.db.Exec("DELETE FROM flow_labels WHERE id = ?", id) })
		return id
	}
	home, away := label(scopeBusinessA, "Home"), label(scopeBusinessB, "Away")
	const deleted int64 = 1 << 40

	labelV1, labelV2 := api.NewLabelAPI(f.service), api.NewLabelAPIV2(f.service)
	creates := map[string]func(ids []int64) error{
		"v1 CreateTask": func(ids []int64) error {
			_, err := f.taskV1.CreateTask(ctx, &flowtaskv1.CreateTaskRequest{ProjectId: &f.projectID, WorkspaceId: &f.workspaceID, Title: "Labelled", Labels: ids})
			return err
		},
		"v2 CreateTask": func(ids []int64) error {
			_, err := f.taskV2.CreateTask(ctx, &flowtaskv2.CreateTaskRequest{ProjectId: f.projectID, Title: "Labelled", Labels: ids})
			return err
		},
	}
	for name, create := range creates {
		before := f.state(t)
		if err := create([]int64{home, away}); err == nil {
			t.Errorf("%s: a label of another business was accepted", name)
		}
		if f.state(t) != before {
			t.Errorf("%s: a refused call created a task", name)
		}
		if err := create([]int64{home}); err != nil {
			t.Errorf("%s: own label: %v", name, err)
		}
	}

	sets := map[string]func(ids []int64) error{
		"v1 UpdateTask": func(ids []int64) error {
			_, err := f.taskV1.UpdateTask(ctx, &flowtaskv1.UpdateTaskRequest{Id: f.taskID, Body: &flowtaskv1.UpdateTaskBody{Labels: ids}})
			return err
		},
		"v2 UpdateTask": func(ids []int64) error {
			_, err := f.taskV2.UpdateTask(ctx, &flowtaskv2.UpdateTaskRequest{Id: f.taskID, Body: &flowtaskv2.UpdateTaskBody{Labels: ids}})
			return err
		},
		"v1 SetTaskLabels": func(ids []int64) error {
			_, err := labelV1.SetTaskLabels(ctx, &flowlabelv1.SetTaskLabelsRequest{TaskId: &f.taskID, LabelIds: ids})
			return err
		},
		"v2 SetTaskLabels": func(ids []int64) error {
			_, err := labelV2.SetTaskLabels(ctx, &flowlabelv2.SetTaskLabelsRequest{TaskId: &f.taskID, LabelIds: ids})
			return err
		},
	}
	for name, set := range sets {
		if _, err := f.db.Exec("UPDATE flow_tasks SET labels = JSON_ARRAY(?) WHERE id = ?", deleted, f.taskID); err != nil {
			t.Fatal(err)
		}
		if err := set([]int64{deleted, away}); err == nil {
			t.Errorf("%s: a label of another business was accepted", name)
		}
		if got := f.taskLabels(t); !slices.Equal(got, []int64{deleted}) {
			t.Errorf("%s: a refused call left labels %v", name, got)
		}
		if err := set([]int64{deleted, home}); err != nil {
			t.Errorf("%s: own label beside one already there: %v", name, err)
		}
		if err := set([]int64{deleted, home}); err != nil {
			t.Errorf("%s: the same labels again: %v", name, err)
		}
		if got := f.taskLabels(t); !slices.Equal(got, []int64{deleted, home}) {
			t.Errorf("%s: labels = %v, want %v", name, got, []int64{deleted, home})
		}
	}
	if err := sets["v2 SetTaskLabels"]([]int64{}); err != nil || len(f.taskLabels(t)) != 0 {
		t.Errorf("clearing labels: %v, left %v", err, f.taskLabels(t))
	}
}

// Marking a task as blocked names the blocker, so the caller has to be able to
// open it. A blocker they cannot open answers like one that does not exist.
func TestAddTaskDependencyTakesATaskTheCallerCanRead(t *testing.T) {
	shared := newScopeFixture(t)
	f, hidden := shared.seed(t), shared.seed(t)
	if _, err := f.db.Exec("DELETE FROM flow_project_members WHERE project_id = ? AND user_id <> ?", hidden.projectID, scopeOwnerA); err != nil {
		t.Fatal(err)
	}
	const none int64 = 1 << 50
	ops := map[string]func(ctx context.Context, blockerID int64) error{
		"v1": func(ctx context.Context, blockerID int64) error {
			_, err := f.taskV1.AddTaskDependency(ctx, &flowtaskv1.AddTaskDependencyRequest{TaskId: f.taskID, Body: &flowtaskv1.AddTaskDependencyBody{DependsOnTaskId: blockerID}})
			return err
		},
		"v2": func(ctx context.Context, blockerID int64) error {
			_, err := f.taskV2.AddTaskDependency(ctx, &flowtaskv2.AddTaskDependencyRequest{TaskId: f.taskID, Body: &flowtaskv2.AddTaskDependencyBody{DependsOnTaskId: blockerID}})
			return err
		},
	}
	t.Cleanup(func() { _, _ = f.db.Exec("DELETE FROM flow_task_dependencies WHERE task_id = ?", f.taskID) })
	for name, add := range ops {
		member := scopeCtx(scopeMemberA, scopeBusinessA)
		missing, err := add(member, none), add(member, hidden.taskID)
		if err == nil || missing == nil || err.Error() != missing.Error() {
			t.Errorf("%s: hidden blocker: %v, a missing one answers %v", name, err, missing)
		}
		for _, userID := range []int64{scopeOwnerA, scopeAdminA} {
			if err := add(scopeCtx(userID, scopeBusinessA), hidden.taskID); err != nil {
				t.Errorf("%s: user %d, who can open the blocker: %v", name, userID, err)
			}
		}
	}
}
