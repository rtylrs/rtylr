package application

import (
	"context"
	"database/sql"
	"errors"
	"testing"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/hubprofile"
)

const (
	scopeHome  = v2Business
	scopeAway  = v2Business + 1
	scopeOwner = v2UserB

	scopeAdmin    int64 = 941001 // admin of the home business, on no project
	scopeLead     int64 = 941002 // project role admin
	scopeMember   int64 = 941003 // project role member
	scopeViewer   int64 = 941004 // project role viewer
	scopeNobody   int64 = 941005 // home business, no role
	scopeBoth     int64 = 941006 // project member at home, admin away
	scopeOutsider int64 = 941007 // admin away, not in the home business
	scopeStray    int64 = 941008 // member away, leftover admin row at home
)

// scopeResolver answers like the central resolver: an access level in each
// business the user belongs to and "not in this business" in every other.
type scopeResolver map[int64]map[int64]authorization.EffectiveAccess

func (r scopeResolver) GetProfile(_ context.Context, userID, businessID int64) (hubprofile.Profile, error) {
	access, ok := r[businessID][userID]
	if !ok {
		return hubprofile.Profile{}, hubprofile.ErrNotInBusiness
	}
	return hubprofile.Profile{EffectiveAccess: &access}, nil
}

func newScopeResolver() scopeResolver {
	plain, admin := authorization.EffectiveAccess{}, authorization.EffectiveAccess{IsAdmin: true}
	return scopeResolver{
		scopeHome: {
			scopeOwner: {IsOwner: true}, scopeAdmin: admin, scopeLead: plain, scopeMember: plain,
			scopeViewer: plain, scopeNobody: plain, scopeBoth: plain,
		},
		scopeAway: {scopeBoth: admin, scopeOutsider: admin, scopeStray: plain},
	}
}

type scopeRows struct {
	workspaceID, projectID, taskID int64
}

func scopeInsert(ctx context.Context, t *testing.T, db *sql.DB, query string, args ...any) int64 {
	t.Helper()
	res, err := db.ExecContext(ctx, query, args...)
	if err != nil {
		t.Fatalf("seed %q: %v", query, err)
	}
	id, err := res.LastInsertId()
	if err != nil {
		t.Fatalf("seed id: %v", err)
	}
	return id
}

// seedScopeRows writes a workspace, project and task with the business ids given,
// so legacy shapes can be written as they were stored.
func seedScopeRows(ctx context.Context, t *testing.T, db *sql.DB, workspaceBusiness, projectBusiness, taskBusiness, ownerID int64, personal bool) scopeRows {
	t.Helper()
	var r scopeRows
	r.workspaceID = scopeInsert(ctx, t, db, `INSERT INTO flow_workspaces (owner_id, business_id, name, created_by) VALUES (?, ?, 'Scope', ?)`,
		ownerID, workspaceBusiness, ownerID)
	r.projectID = scopeInsert(ctx, t, db, `INSERT INTO flow_projects (workspace_id, owner_id, business_id, name, visibility, is_personal, created_by) VALUES (?, ?, ?, 'Scope', 'private', ?, ?)`,
		r.workspaceID, ownerID, projectBusiness, personal, ownerID)
	r.taskID = scopeInsert(ctx, t, db, `INSERT INTO flow_tasks (project_id, workspace_id, owner_id, business_id, title, reporter_id) VALUES (?, ?, ?, ?, 'Scope', ?)`,
		r.projectID, r.workspaceID, ownerID, taskBusiness, ownerID)
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, "DELETE FROM flow_tasks WHERE id = ?", r.taskID)
		_, _ = db.ExecContext(ctx, "DELETE FROM flow_project_members WHERE project_id = ?", r.projectID)
		_, _ = db.ExecContext(ctx, "DELETE FROM flow_projects WHERE id = ?", r.projectID)
		_, _ = db.ExecContext(ctx, "DELETE FROM flow_workspace_members WHERE workspace_id = ?", r.workspaceID)
		_, _ = db.ExecContext(ctx, "DELETE FROM flow_workspaces WHERE id = ?", r.workspaceID)
	})
	return r
}

func addScopeMember(ctx context.Context, t *testing.T, db *sql.DB, projectID, userID int64, role string) {
	t.Helper()
	scopeInsert(ctx, t, db, `INSERT INTO flow_project_members (project_id, user_id, role) VALUES (?, ?, ?)`, projectID, userID, role)
}

func seedHomeRows(ctx context.Context, t *testing.T, db *sql.DB) scopeRows {
	t.Helper()
	r := seedScopeRows(ctx, t, db, scopeHome, scopeHome, scopeHome, scopeOwner, false)
	for userID, role := range map[int64]string{
		scopeLead: "admin", scopeMember: "member", scopeViewer: "viewer", scopeBoth: "member", scopeStray: "admin",
	} {
		addScopeMember(ctx, t, db, r.projectID, userID, role)
	}
	scopeInsert(ctx, t, db, `INSERT INTO flow_workspace_members (workspace_id, user_id, role) VALUES (?, ?, 'admin')`, r.workspaceID, scopeStray)
	return r
}

// highestRole is the highest role a check lets through, or "" for none.
func highestRole(check func(minRole string) error) string {
	highest := ""
	for _, role := range []string{domain.FlowRoleViewer, domain.FlowRoleMember, domain.FlowRoleAdmin} {
		if check(role) == nil {
			highest = role
		}
	}
	return highest
}

func TestRoleChecksConfirmTheActiveBusiness(t *testing.T) {
	svc, ctx, db := v2Svc(t)
	svc.hubProfiles = newScopeResolver()
	r := seedHomeRows(ctx, t, db)

	for _, tc := range []struct {
		name               string
		userID, businessID int64
		project, workspace string
	}{
		{"business owner", scopeOwner, scopeHome, "admin", "admin"},
		{"business admin", scopeAdmin, scopeHome, "admin", "admin"},
		{"project admin", scopeLead, scopeHome, "admin", ""},
		{"project member", scopeMember, scopeHome, "member", ""},
		{"project viewer", scopeViewer, scopeHome, "viewer", ""},
		{"colleague without a role", scopeNobody, scopeHome, "", ""},
		{"user of both, home active", scopeBoth, scopeHome, "member", ""},
		{"user of both, away active", scopeBoth, scopeAway, "", ""},
		{"admin of another business", scopeOutsider, scopeAway, "", ""},
		{"leftover rows, another business active", scopeStray, scopeAway, "", ""},
		{"project member with no business", scopeMember, 0, "", ""},
		{"no user", 0, scopeHome, "", ""},
	} {
		t.Run(tc.name, func(t *testing.T) {
			if got := highestRole(func(role string) error {
				return svc.RequireProjectRole(ctx, r.projectID, tc.userID, tc.businessID, role)
			}); got != tc.project {
				t.Errorf("project role = %q, want %q", got, tc.project)
			}
			if got := highestRole(func(role string) error {
				return svc.RequireTaskRole(ctx, r.taskID, tc.userID, tc.businessID, role)
			}); got != tc.project {
				t.Errorf("task role = %q, want %q", got, tc.project)
			}
			if got := highestRole(func(role string) error {
				return svc.RequireWorkspaceRole(ctx, r.workspaceID, tc.userID, tc.businessID, role)
			}); got != tc.workspace {
				t.Errorf("workspace role = %q, want %q", got, tc.workspace)
			}
			if got, want := svc.CanReadTask(ctx, tc.userID, tc.businessID, r.taskID), tc.project != ""; got != want {
				t.Errorf("CanReadTask = %v, want %v", got, want)
			}
		})
	}
}

// A missing id answers exactly as someone else's does.
func TestRoleChecksRefuseMissingResources(t *testing.T) {
	svc, ctx, db := v2Svc(t)
	svc.hubProfiles = newScopeResolver()
	r := seedHomeRows(ctx, t, db)
	const missing int64 = 1 << 50

	checks := map[string]func(userID, businessID, projectID, taskID, workspaceID int64) error{
		"project": func(userID, businessID, projectID, _, _ int64) error {
			return svc.RequireProjectRole(ctx, projectID, userID, businessID, domain.FlowRoleViewer)
		},
		"task": func(userID, businessID, _, taskID, _ int64) error {
			return svc.RequireTaskRole(ctx, taskID, userID, businessID, domain.FlowRoleViewer)
		},
		"workspace": func(userID, businessID, _, _, workspaceID int64) error {
			return svc.RequireWorkspaceRole(ctx, workspaceID, userID, businessID, domain.FlowRoleViewer)
		},
		"comment": func(userID, businessID, projectID, _, _ int64) error {
			return svc.RequireCommentRole(ctx, missing, userID, businessID, domain.FlowRoleViewer)
		},
	}
	for name, check := range checks {
		foreign := check(scopeOutsider, scopeAway, r.projectID, r.taskID, r.workspaceID)
		for _, id := range []int64{missing, 0, -1} {
			got := check(scopeAdmin, scopeHome, id, id, id)
			if !errors.Is(got, domain.ErrUnauthorized) {
				t.Errorf("%s %d = %v, want ErrUnauthorized", name, id, got)
			}
			if foreign == nil || got == nil || foreign.Error() != got.Error() {
				t.Errorf("%s: foreign answers %v, missing answers %v", name, foreign, got)
			}
		}
	}
}

// Topics carry no business, so a user of two businesses keeps both live
// whichever is active, and a leftover row opens nothing.
func TestTopicsFollowBusinessMembership(t *testing.T) {
	svc, ctx, db := v2Svc(t)
	svc.hubProfiles = newScopeResolver()
	r := seedHomeRows(ctx, t, db)

	for userID, want := range map[int64]bool{
		scopeOwner: true, scopeAdmin: true, scopeMember: true, scopeViewer: true, scopeBoth: true,
		scopeNobody: false, scopeOutsider: false, scopeStray: false,
	} {
		if got := svc.CanSubscribeProject(ctx, userID, r.projectID); got != want {
			t.Errorf("CanSubscribeProject(%d) = %v, want %v", userID, got, want)
		}
		if got := svc.CanSubscribeTask(ctx, userID, r.taskID); got != want {
			t.Errorf("CanSubscribeTask(%d) = %v, want %v", userID, got, want)
		}
	}
	for userID, want := range map[int64]bool{scopeOwner: true, scopeMember: false, scopeStray: false} {
		if got := svc.CanSubscribeWorkspace(ctx, userID, r.workspaceID); got != want {
			t.Errorf("CanSubscribeWorkspace(%d) = %v, want %v", userID, got, want)
		}
	}

	svc.hubProfiles = nil
	if svc.CanSubscribeProject(ctx, scopeOwner, r.projectID) || svc.CanSubscribeTask(ctx, scopeOwner, r.taskID) ||
		svc.CanSubscribeWorkspace(ctx, scopeOwner, r.workspaceID) {
		t.Error("a topic opened without a membership lookup")
	}
}

// Personal work, as stored today and as older releases stored it.
func TestPersonalWorkStaysWithItsOwner(t *testing.T) {
	for _, tc := range []struct {
		name                                             string
		workspaceBusiness, projectBusiness, taskBusiness int64
		colleague                                        string
	}{
		{"current bucket", scopeHome, scopeHome, scopeHome, "member"},
		{"bucket stored with the user id", scopeHome, scopeOwner, scopeHome, "member"},
		{"bucket and workspace without a business", 0, scopeOwner, scopeHome, "member"},
		{"nothing carries a business", 0, 0, 0, ""},
	} {
		t.Run(tc.name, func(t *testing.T) {
			svc, ctx, db := v2Svc(t)
			svc.hubProfiles = newScopeResolver()
			r := seedScopeRows(ctx, t, db, tc.workspaceBusiness, tc.projectBusiness, tc.taskBusiness, scopeOwner, true)
			addScopeMember(ctx, t, db, r.projectID, scopeMember, "member")
			addScopeMember(ctx, t, db, r.projectID, scopeStray, "admin")

			taskRole := func(userID, businessID int64) string {
				return highestRole(func(role string) error {
					return svc.RequireTaskRole(ctx, r.taskID, userID, businessID, role)
				})
			}
			if got := taskRole(scopeOwner, scopeHome); got != "admin" {
				t.Errorf("owner's role on their own task = %q, want admin", got)
			}
			if !svc.CanReadTask(ctx, scopeOwner, scopeHome, r.taskID) {
				t.Error("owner cannot read their own task")
			}
			if !svc.CanSubscribeTask(ctx, scopeOwner, r.taskID) {
				t.Error("owner cannot follow their own task live")
			}
			if err := svc.RequireProjectRole(ctx, r.projectID, scopeOwner, scopeHome, domain.FlowRoleAdmin); err != nil {
				t.Errorf("owner's role on their own bucket: %v", err)
			}
			if got := taskRole(scopeMember, scopeHome); got != tc.colleague {
				t.Errorf("colleague's role = %q, want %q", got, tc.colleague)
			}
			if got := taskRole(scopeStray, scopeAway); got != "" {
				t.Errorf("leftover row opens the task as %q", got)
			}
			if got := taskRole(scopeOutsider, scopeAway); got != "" {
				t.Errorf("another business's admin opens the task as %q", got)
			}
		})
	}
}
