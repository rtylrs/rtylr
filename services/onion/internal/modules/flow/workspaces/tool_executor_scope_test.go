package workspaces

import (
	"context"
	"testing"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/application"
	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/testsupport"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/testutil"
)

// The assistant's task tools read only from the active business, even for a
// user who is on the project and belongs to both businesses.
func TestTaskToolsFollowTheActiveBusiness(t *testing.T) {
	const homeID, awayID, userID int64 = 943100, 943200, 943001
	db := testutil.OpenDB(t)
	ctx := context.Background()
	testutil.GrantBusinessAccess(t, db, homeID, userID)
	testutil.GrantBusinessAccess(t, db, awayID, userID)
	repo := testsupport.NewRepository(db)
	m := &Module{service: application.NewService(ctx, repo)}

	projectID, err := repo.CreateProject(ctx, domain.ProjectInput{
		OwnerID: userID, BusinessID: homeID, Name: "Tool scope", CreatedBy: userID,
	})
	if err != nil {
		t.Fatalf("CreateProject: %v", err)
	}
	taskID, err := repo.CreateTask(ctx, domain.TaskInput{
		ProjectID: projectID, OwnerID: userID, BusinessID: homeID, Title: "Tool scope", ReporterID: userID,
	})
	if err != nil {
		t.Fatalf("CreateTask: %v", err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, "DELETE FROM flow_tasks WHERE id = ?", taskID)
		_, _ = db.ExecContext(ctx, "DELETE FROM flow_statuses WHERE project_id = ?", projectID)
		_, _ = db.ExecContext(ctx, "DELETE FROM flow_projects WHERE id = ?", projectID)
	})

	for businessID, want := range map[int64]bool{homeID: true, awayID: false} {
		active := authPkg.WithAuthUser(ctx, &authPkg.AuthUser{UserID: userID, BusinessID: businessID})
		if _, err := m.executeGetTaskTool(active, map[string]any{"task_id": taskID}); (err == nil) != want {
			t.Errorf("get task with business %d active: err = %v, want allowed %v", businessID, err, want)
		}
		if _, err := m.executeListTasksTool(active, map[string]any{"project": projectID}); (err == nil) != want {
			t.Errorf("list tasks with business %d active: err = %v, want allowed %v", businessID, err, want)
		}
	}
}
