package api_test

import (
	"context"
	"slices"
	"testing"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/api"
	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/platform/cache/cacher"
	flowdashboardv1 "github.com/voxire/voxie/gen/go/flow/dashboard/v1"
	flowdashboardv2 "github.com/voxire/voxie/gen/go/flow/dashboard/v2"
	flowtaskv1 "github.com/voxire/voxie/gen/go/flow/task/v1"
	flowtaskv2 "github.com/voxire/voxie/gen/go/flow/task/v2"
)

// Someone who works in two businesses sees the tasks of the one they are
// acting in. Each list is read twice, so the second read comes from the cache.
func TestMyTasksFollowTheActiveBusiness(t *testing.T) {
	f := newScopeFixture(t)
	ctx := context.Background()
	if err := cacher.InitializeLocalCache(ctx); err != nil {
		t.Fatalf("InitializeLocalCache: %v", err)
	}
	cacher.DisableRedisForProcess(ctx)

	user := scopeBoth
	want := map[int64]int64{}
	workspaces := map[int64]int64{}
	for businessID, ownerID := range map[int64]int64{scopeBusinessA: scopeOwnerA, scopeBusinessB: scopeOwnerB} {
		workspaceID := scopeExec(t, f.db, "INSERT INTO flow_workspaces (owner_id, business_id, name, created_by) VALUES (?, ?, 'Mine', ?)", ownerID, businessID, ownerID)
		scopeExec(t, f.db, "INSERT INTO flow_workspace_members (workspace_id, user_id, role) VALUES (?, ?, 'member')", workspaceID, user)
		projectID, err := f.repo.CreateProject(ctx, domain.ProjectInput{
			WorkspaceID: workspaceID, OwnerID: ownerID, BusinessID: businessID, Name: "Mine", CreatedBy: ownerID,
		})
		if err != nil {
			t.Fatalf("CreateProject: %v", err)
		}
		taskID, err := f.repo.CreateTask(ctx, domain.TaskInput{
			ProjectID: projectID, WorkspaceID: workspaceID, OwnerID: ownerID, BusinessID: businessID,
			Title: "Mine", ReporterID: ownerID, AssigneeID: &user,
		})
		if err != nil {
			t.Fatalf("CreateTask: %v", err)
		}
		want[businessID], workspaces[businessID] = taskID, workspaceID
		t.Cleanup(func() {
			for query, id := range map[string]int64{
				"DELETE FROM flow_tasks WHERE id = ?":                       taskID,
				"DELETE FROM flow_statuses WHERE project_id = ?":            projectID,
				"DELETE FROM flow_projects WHERE id = ?":                    projectID,
				"DELETE FROM flow_workspace_members WHERE workspace_id = ?": workspaceID,
				"DELETE FROM flow_workspaces WHERE id = ?":                  workspaceID,
			} {
				if _, err := f.db.ExecContext(context.Background(), query, id); err != nil {
					t.Errorf("cleanup %q: %v", query, err)
				}
			}
		})
	}

	dashboardV1, dashboardV2 := api.NewDashboardAPI(f.service), api.NewDashboardAPIV2(f.service)
	lists := map[string]func(ctx context.Context, businessID int64) ([]int64, error){
		"v1 my tasks": func(ctx context.Context, _ int64) (ids []int64, err error) {
			res, err := f.taskV1.GetMyTasks(ctx, &flowtaskv1.GetMyTasksRequest{})
			for _, task := range res.GetTasks() {
				ids = append(ids, task.GetId())
			}
			return ids, err
		},
		"v2 my tasks": func(ctx context.Context, _ int64) (ids []int64, err error) {
			res, err := f.taskV2.GetMyTasks(ctx, &flowtaskv2.GetMyTasksRequest{})
			for _, task := range res.GetTasks() {
				ids = append(ids, task.GetId())
			}
			return ids, err
		},
		"v1 dashboard": func(ctx context.Context, businessID int64) (ids []int64, err error) {
			workspaceID := workspaces[businessID]
			res, err := dashboardV1.GetFlowDashboard(ctx, &flowdashboardv1.GetFlowDashboardRequest{WorkspaceId: &workspaceID})
			for _, task := range res.GetMyTasks() {
				ids = append(ids, task.GetId())
			}
			return ids, err
		},
		"v2 dashboard": func(ctx context.Context, _ int64) (ids []int64, err error) {
			res, err := dashboardV2.GetFlowDashboard(ctx, &flowdashboardv2.GetFlowDashboardRequest{})
			for _, task := range res.GetMyTasks() {
				ids = append(ids, task.GetId())
			}
			return ids, err
		},
	}
	for name, list := range lists {
		for _, businessID := range []int64{scopeBusinessA, scopeBusinessB, scopeBusinessA, scopeBusinessB} {
			got, err := list(scopeCtx(user, businessID), businessID)
			if err != nil {
				t.Errorf("%s in business %d: %v", name, businessID, err)
			} else if !slices.Equal(got, []int64{want[businessID]}) {
				t.Errorf("%s in business %d = %v, want only task %d", name, businessID, got, want[businessID])
			}
		}
	}
}
