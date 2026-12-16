package flow_insights

import (
	"context"
	"database/sql"
	"fmt"
	"slices"
	"testing"

	"github.com/voxire/onion/internal/modules/flow/insights/internal/domain"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/testutil"
)

const (
	toolBusiness int64 = 945100
	toolOther    int64 = 945200
	toolUser     int64 = 945001
	toolOwner    int64 = 945002
)

// listedProjects answers like Work's own project list.
type listedProjects map[int64][]int64

func (listedProjects) CanSeeProjectReport(context.Context, int64, int64, int64) (bool, error) {
	return false, nil
}

func (l listedProjects) ListedProjectIDs(_ context.Context, _, userID int64) ([]int64, error) {
	return l[userID], nil
}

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

func newToolProject(t *testing.T, db *sql.DB, businessID int64, name, visibility string) int64 {
	t.Helper()
	res, err := db.Exec(`INSERT INTO flow_projects (workspace_id, owner_id, business_id, name, visibility, created_by) VALUES (0, ?, ?, ?, ?, ?)`,
		toolOwner, businessID, name, visibility, toolOwner)
	if err != nil {
		t.Fatalf("seed project: %v", err)
	}
	id, _ := res.LastInsertId()
	t.Cleanup(func() { _, _ = db.Exec("DELETE FROM flow_projects WHERE id = ?", id) })
	return id
}

// Each tool takes the permission its page takes, and no other is enough.
func TestInsightToolsTakeTheirPagesPermission(t *testing.T) {
	db := testutil.OpenDB(t)
	testutil.GrantBusinessAccess(t, db, toolBusiness, toolUser)
	m := NewModule(context.Background(), db)
	m.SetProjectAccess(listedProjects{})

	needs := map[string]string{
		getFlowInsightsToolName:     "flow:tasks:view",
		getFlowTeamWorkloadToolName: "flow:team:manage",
		getFlowRoadmapToolName:      "flow:projects:view",
	}
	for name, needed := range needs {
		others := []string{"crm:customers:view"}
		for _, permission := range needs {
			if permission != needed {
				others = append(others, permission)
			}
		}
		if _, handled, err := m.ExecuteCaretTool(asToolUser(toolUser, toolBusiness, others...), name, nil); !handled || err == nil {
			t.Errorf("%s without %s: handled = %v, err = %v", name, needed, handled, err)
		}
		if _, handled, err := m.ExecuteCaretTool(asToolUser(toolUser, toolBusiness, needed), name, nil); !handled || err != nil {
			t.Errorf("%s with %s: handled = %v, err = %v", name, needed, handled, err)
		}
	}
	if _, handled, err := m.ExecuteCaretTool(asToolUser(toolUser, toolBusiness), "flow.list_tasks", nil); handled || err != nil {
		t.Errorf("another module's tool: handled = %v, err = %v", handled, err)
	}
}

// The roadmap lists the projects Work lists for the caller, not the business's
// whole set.
func TestRoadmapToolListsTheCallersProjects(t *testing.T) {
	db := testutil.OpenDB(t)
	testutil.GrantBusinessAccess(t, db, toolBusiness, toolUser, toolOwner)
	mine := newToolProject(t, db, toolBusiness, "Mine", "private")
	hidden := newToolProject(t, db, toolBusiness, "Hidden", "private")
	foreign := newToolProject(t, db, toolOther, "Foreign", "public")

	m := NewModule(context.Background(), db)
	m.SetProjectAccess(listedProjects{toolUser: {mine, foreign}, toolOwner: {mine, hidden}})
	for userID, want := range map[int64][]int64{toolUser: {mine}, toolOwner: {mine, hidden}} {
		out, _, err := m.ExecuteCaretTool(asToolUser(userID, toolBusiness, "flow:projects:view"), getFlowRoadmapToolName, nil)
		if err != nil {
			t.Fatalf("user %d: %v", userID, err)
		}
		projects, ok := out["projects"].([]domain.RoadmapProject)
		if !ok {
			t.Fatalf("projects is %T", out["projects"])
		}
		var got []int64
		for _, p := range projects {
			got = append(got, p.ID)
		}
		if !slices.Equal(got, want) || out["returned"] != len(want) {
			t.Errorf("user %d: projects %v returned %v, want %v", userID, got, fmt.Sprint(out["returned"]), want)
		}
	}
}
