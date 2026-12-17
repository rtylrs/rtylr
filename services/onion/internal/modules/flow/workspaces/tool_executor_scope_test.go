package workspaces

import (
	"context"
	"database/sql"
	"strings"
	"testing"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/application"
	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/testsupport"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/hubprofile"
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

const (
	toolHome int64 = 944100
	toolAway int64 = 944200

	toolOwner     int64 = 944001 // plain member of home, owns the private project
	toolViewer    int64 = 944002 // viewer on the private project
	toolNobody    int64 = 944003 // in home, on no project
	toolColleague int64 = 944004 // in home, on no project
	toolAwayAdmin int64 = 944201 // admin of away only
)

// toolProfiles answers like the central resolver: found only inside the
// business the user belongs to.
type toolProfiles struct{}

func (toolProfiles) GetProfile(_ context.Context, userID, businessID int64) (hubprofile.Profile, error) {
	var access authorization.EffectiveAccess
	switch {
	case businessID == toolHome && userID >= toolOwner && userID <= toolColleague:
	case businessID == toolAway && userID == toolAwayAdmin:
		access.IsAdmin = true
	default:
		return hubprofile.Profile{}, hubprofile.ErrUserNotFound
	}
	return hubprofile.Profile{EffectiveAccess: &access}, nil
}

// asToolUser is a signed-in user with the given Work permissions.
func asToolUser(userID, businessID int64, permissions ...string) context.Context {
	scopes := make(map[string][]authorization.Scope, len(permissions))
	for _, permission := range permissions {
		scopes[permission] = []authorization.Scope{{Type: "flow_project", ID: "1"}}
	}
	return authPkg.WithAuthUser(context.Background(), &authPkg.AuthUser{
		UserID: userID, BusinessID: businessID,
		EffectiveAccess: &authorization.EffectiveAccess{
			BusinessID: businessID, AuthorizationVersion: 1,
			Apps: []authorization.EffectiveAppAccess{{
				AppID: authorization.AppFlow, Licensed: true, HasAccess: true,
				Permissions: permissions, PermissionScopes: scopes,
			}},
		},
	})
}

func toolCount(t *testing.T, db *sql.DB, query string, args ...any) int {
	t.Helper()
	var n int
	if err := db.QueryRowContext(context.Background(), query, args...).Scan(&n); err != nil {
		t.Fatalf("count %q: %v", query, err)
	}
	return n
}

// The create task tool gives the same answers as the create task request: the
// member role on a given project, colleagues and labels of the active business,
// and nothing written when it refuses.
func TestCreateTaskToolChecksWhatItIsGiven(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	testutil.GrantBusinessAccess(t, db, toolHome, toolOwner, toolViewer, toolNobody, toolColleague)
	testutil.GrantBusinessAccess(t, db, toolAway, toolAwayAdmin)
	repo := testsupport.NewRepository(db)
	service := application.NewService(ctx, repo)
	service.SetHubProfileResolver(toolProfiles{})
	m := &Module{service: service}

	newProject := func(businessID, ownerID int64) int64 {
		id, err := repo.CreateProject(ctx, domain.ProjectInput{
			OwnerID: ownerID, BusinessID: businessID, Name: "Create tool", CreatedBy: ownerID,
			Visibility: domain.VisibilityPrivate,
		})
		if err != nil {
			t.Fatalf("CreateProject: %v", err)
		}
		return id
	}
	newLabel := func(businessID int64) int64 {
		id, err := repo.CreateLabelV2(ctx, businessID, "Create tool", "#111111")
		if err != nil {
			t.Fatalf("CreateLabelV2: %v", err)
		}
		return id
	}
	home, other, away := newProject(toolHome, toolOwner), newProject(toolHome, toolOwner), newProject(toolAway, toolAwayAdmin)
	homeLabel, awayLabel := newLabel(toolHome), newLabel(toolAway)
	t.Cleanup(func() {
		for _, query := range []string{
			"DELETE a FROM flow_task_activity a JOIN flow_tasks t ON t.id = a.task_id WHERE t.business_id IN (?, ?)",
			"DELETE m FROM flow_project_members m JOIN flow_projects p ON p.id = m.project_id WHERE p.business_id IN (?, ?)",
			"DELETE s FROM flow_statuses s JOIN flow_projects p ON p.id = s.project_id WHERE p.business_id IN (?, ?)",
			"DELETE c FROM flow_project_columns c JOIN flow_projects p ON p.id = c.project_id WHERE p.business_id IN (?, ?)",
			"DELETE FROM flow_tasks WHERE business_id IN (?, ?)",
			"DELETE FROM flow_projects WHERE business_id IN (?, ?)",
			"DELETE FROM flow_labels WHERE business_id IN (?, ?)",
			"DELETE FROM flow_workspaces WHERE business_id IN (?, ?)",
		} {
			if _, err := db.ExecContext(ctx, query, toolHome, toolAway); err != nil {
				t.Errorf("cleanup %q: %v", query, err)
			}
		}
	})
	if err := repo.AddProjectMember(ctx, domain.AddProjectMemberInput{
		ProjectID: home, BusinessID: toolHome, UserID: toolViewer, Role: domain.FlowRoleViewer,
	}); err != nil {
		t.Fatalf("AddProjectMember: %v", err)
	}
	otherTask, err := repo.CreateTask(ctx, domain.TaskInput{
		ProjectID: other, OwnerID: toolOwner, BusinessID: toolHome, Title: "Elsewhere", ReporterID: toolOwner,
	})
	if err != nil {
		t.Fatalf("CreateTask: %v", err)
	}

	const create, assign = "flow:tasks:create", "flow:tasks:assign"
	rows := func() [2]int {
		return [2]int{
			toolCount(t, db, "SELECT COUNT(*) FROM flow_tasks WHERE business_id IN (?, ?)", toolHome, toolAway),
			toolCount(t, db, "SELECT COUNT(*) FROM flow_project_members WHERE project_id IN (?, ?, ?)", home, other, away),
		}
	}
	refused := []struct {
		name  string
		ctx   context.Context
		input map[string]any
	}{
		{"project of another business", asToolUser(toolOwner, toolHome, create, assign), map[string]any{"project_id": away}},
		{"project of another business with an assignee", asToolUser(toolOwner, toolHome, create, assign), map[string]any{"project_id": away, "assignee_id": toolColleague}},
		{"admin of another business", asToolUser(toolAwayAdmin, toolAway, create, assign), map[string]any{"project_id": home}},
		{"private project without a role", asToolUser(toolNobody, toolHome, create, assign), map[string]any{"project_id": home}},
		{"private project without a role, assigned to self", asToolUser(toolNobody, toolHome, create, assign), map[string]any{"project_id": home, "assignee_id": "me"}},
		{"viewer", asToolUser(toolViewer, toolHome, create, assign), map[string]any{"project_id": home}},
		{"missing project", asToolUser(toolOwner, toolHome, create, assign), map[string]any{"project_id": int64(999999999)}},
	}
	for _, tc := range refused {
		t.Run(tc.name, func(t *testing.T) {
			before := rows()
			tc.input["title"] = tc.name
			_, _, err := m.ExecuteCaretTool(tc.ctx, createTaskToolName, tc.input)
			if want := "You can't add tasks to that project, or it doesn't exist"; err == nil || err.Error() != want {
				t.Errorf("err = %v, want %q", err, want)
			}
			if after := rows(); after != before {
				t.Errorf("tasks and members went from %v to %v", before, after)
			}
		})
	}

	owner := asToolUser(toolOwner, toolHome, create, assign)
	invalid := []struct {
		name  string
		ctx   context.Context
		input map[string]any
	}{
		{"assignee from another business", owner, map[string]any{"project_id": home, "assignee_id": toolAwayAdmin}},
		{"assignee without the assign permission", asToolUser(toolOwner, toolHome, create), map[string]any{"project_id": home, "assignee_id": toolColleague}},
		{"parent in another project", owner, map[string]any{"project_id": home, "parent_task_id": otherTask}},
		{"label of another business", owner, map[string]any{"project_id": home, "labels": []any{homeLabel, awayLabel}}},
		{"missing label", owner, map[string]any{"project_id": home, "labels": []any{int64(999999999)}}},
	}
	for _, tc := range invalid {
		t.Run(tc.name, func(t *testing.T) {
			before := rows()
			tc.input["title"] = tc.name
			if _, _, err := m.ExecuteCaretTool(tc.ctx, createTaskToolName, tc.input); err == nil {
				t.Error("the task was created")
			}
			if after := rows(); after != before {
				t.Errorf("tasks and members went from %v to %v", before, after)
			}
		})
	}

	t.Run("own project", func(t *testing.T) {
		out, _, err := m.ExecuteCaretTool(owner, createTaskToolName, map[string]any{
			"title": "Own project", "project_id": home, "assignee_id": toolColleague, "labels": []any{homeLabel, homeLabel},
		})
		if err != nil {
			t.Fatalf("create: %v", err)
		}
		if got := out["task"].(map[string]any)["project_id"]; got != home {
			t.Errorf("project_id = %v, want %d", got, home)
		}
		if n := toolCount(t, db, "SELECT COUNT(*) FROM flow_project_members WHERE project_id = ? AND user_id = ?", home, toolColleague); n != 1 {
			t.Errorf("the assignee holds %d member rows, want 1", n)
		}
	})

	t.Run("project under another key", func(t *testing.T) {
		for _, tc := range []struct {
			input map[string]any
			want  string
		}{
			{map[string]any{"project": ""}, "my tasks"},
			{map[string]any{"project": " ", "project_name": ""}, "my tasks"},
			{map[string]any{"project": float64(0)}, "my tasks"},
			{map[string]any{"project": "0", "project_name": "0"}, "my tasks"},
			{map[string]any{"project": float64(home)}, "home"},
			{map[string]any{"project": float64(away)}, "refused"},
			{map[string]any{"project": "Create tool"}, "refused"},
			{map[string]any{"project_name": "Create tool"}, "refused"},
			{map[string]any{"project_name": float64(home)}, "refused"},
			{map[string]any{"project_id": float64(home), "project": float64(home)}, "home"},
			{map[string]any{"project_id": float64(home), "project": float64(other)}, "refused"},
			{map[string]any{"project_id": float64(home), "project": "Create tool"}, "home"},
		} {
			tc.input["title"] = "Another key"
			got := "refused"
			if out, _, err := m.ExecuteCaretTool(owner, createTaskToolName, tc.input); err == nil {
				got = "my tasks"
				if out["task"].(map[string]any)["project_id"] == home {
					got = "home"
				}
			}
			if got != tc.want {
				t.Errorf("%v: %s, want %s", tc.input, got, tc.want)
			}
		}
	})

	t.Run("title length counts characters", func(t *testing.T) {
		for length, want := range map[int]bool{500: true, 501: false} {
			_, _, err := m.ExecuteCaretTool(owner, createTaskToolName, map[string]any{"title": strings.Repeat("م", length), "project_id": home})
			if (err == nil) != want {
				t.Errorf("%d characters: err = %v, want allowed %v", length, err, want)
			}
		}
	})

	t.Run("no project goes to My Tasks", func(t *testing.T) {
		out, _, err := m.ExecuteCaretTool(asToolUser(toolNobody, toolHome, create), createTaskToolName, map[string]any{
			"title": "My own", "assignee_id": "me",
		})
		if err != nil {
			t.Fatalf("create: %v", err)
		}
		if n := toolCount(t, db,
			"SELECT COUNT(*) FROM flow_projects WHERE id = ? AND owner_id = ? AND business_id = ? AND is_personal = TRUE",
			out["task"].(map[string]any)["project_id"], toolNobody, toolHome); n != 1 {
			t.Errorf("the task did not land in the caller's My Tasks: %v", out)
		}
	})
}
