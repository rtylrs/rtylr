package infrastructure_test

import (
	"context"
	"errors"
	"testing"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/testsupport"
	"github.com/voxire/onion/internal/testutil"
)

// The member statements write only inside the business they are given.
func TestProjectMemberWritesStayInTheBusiness(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := testsupport.NewRepository(db)
	ctx := context.Background()
	const memberID int64 = 942001

	projectID, err := repo.CreateProject(ctx, domain.ProjectInput{
		OwnerID: testutil.OwnerID, BusinessID: testutil.BusinessID, Name: "MemberScope", CreatedBy: testutil.OwnerID,
	})
	if err != nil {
		t.Fatalf("CreateProject: %v", err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, "DELETE FROM flow_project_members WHERE project_id = ?", projectID)
		_, _ = db.ExecContext(ctx, "DELETE FROM flow_projects WHERE id = ?", projectID)
	})
	role := func() string {
		got, roleErr := repo.GetProjectMemberRole(ctx, projectID, memberID)
		if roleErr != nil {
			return ""
		}
		return got
	}
	add := func(businessID int64, newRole string) error {
		return repo.AddProjectMember(ctx, domain.AddProjectMemberInput{
			ProjectID: projectID, BusinessID: businessID, UserID: memberID, Role: newRole,
		})
	}

	if err := add(testutil.OtherBusinessID, "admin"); !errors.Is(err, domain.ErrUnauthorized) || role() != "" {
		t.Errorf("add from another business: err = %v, role = %q", err, role())
	}
	if err := repo.RemoveProjectMember(ctx, domain.RemoveProjectMemberInput{
		ProjectID: projectID, BusinessID: testutil.BusinessID, UserID: memberID,
	}); err == nil {
		t.Error("removing someone who is not on the project reported success")
	}
	if err := repo.UpdateProjectMemberRole(ctx, domain.UpdateProjectMemberRoleInput{
		ProjectID: projectID, BusinessID: testutil.BusinessID, UserID: memberID, Role: "admin",
	}); err == nil {
		t.Error("changing the role of someone who is not on the project reported success")
	}
	for _, newRole := range []string{"member", "member", "viewer"} {
		if err := add(testutil.BusinessID, newRole); err != nil || role() != newRole {
			t.Errorf("add as %s: err = %v, role = %q", newRole, err, role())
		}
	}
	// The role is the one already stored, so nothing would change either way.
	if err := add(testutil.OtherBusinessID, "viewer"); !errors.Is(err, domain.ErrUnauthorized) {
		t.Errorf("repeated add from another business: err = %v", err)
	}
	if err := repo.UpdateProjectMemberRole(ctx, domain.UpdateProjectMemberRoleInput{
		ProjectID: projectID, BusinessID: testutil.OtherBusinessID, UserID: memberID, Role: "admin",
	}); err == nil || role() != "viewer" {
		t.Errorf("role change from another business: err = %v, role = %q", err, role())
	}
	if err := repo.RemoveProjectMember(ctx, domain.RemoveProjectMemberInput{
		ProjectID: projectID, BusinessID: testutil.OtherBusinessID, UserID: memberID,
	}); err == nil || role() != "viewer" {
		t.Errorf("remove from another business: err = %v, role = %q", err, role())
	}
	for range 2 {
		if err := repo.UpdateProjectMemberRole(ctx, domain.UpdateProjectMemberRoleInput{
			ProjectID: projectID, BusinessID: testutil.BusinessID, UserID: memberID, Role: "admin",
		}); err != nil || role() != "admin" {
			t.Errorf("role change: err = %v, role = %q", err, role())
		}
	}
	if err := repo.RemoveProjectMember(ctx, domain.RemoveProjectMemberInput{
		ProjectID: projectID, BusinessID: testutil.BusinessID, UserID: memberID,
	}); err != nil || role() != "" {
		t.Errorf("remove: err = %v, role = %q", err, role())
	}
}

// An old My Tasks bucket holds its owner's user id where the business belongs.
// The member statements read the business from its workspace, so a business
// whose id happens to equal that user id does not reach it.
func TestProjectMemberWritesReadOldMyTasksBuckets(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := testsupport.NewRepository(db)
	ctx := context.Background()
	const ownerID, memberID int64 = 942010, 942011

	insert := func(query string, args ...any) int64 {
		t.Helper()
		res, err := db.ExecContext(ctx, query, args...)
		if err != nil {
			t.Fatalf("seed: %v", err)
		}
		id, _ := res.LastInsertId()
		return id
	}
	workspaceID := insert(`INSERT INTO flow_workspaces (owner_id, business_id, name, created_by) VALUES (?, ?, 'Bucket', ?)`,
		ownerID, testutil.BusinessID, ownerID)
	bucketID := insert(`INSERT INTO flow_projects (workspace_id, owner_id, business_id, name, is_personal, created_by) VALUES (?, ?, ?, 'My Tasks', TRUE, ?)`,
		workspaceID, ownerID, ownerID, ownerID)
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, "DELETE FROM flow_project_members WHERE project_id = ?", bucketID)
		_, _ = db.ExecContext(ctx, "DELETE FROM flow_projects WHERE id = ?", bucketID)
		_, _ = db.ExecContext(ctx, "DELETE FROM flow_workspaces WHERE id = ?", workspaceID)
	})

	for _, tc := range []struct {
		businessID int64
		allowed    bool
	}{{ownerID, false}, {testutil.OtherBusinessID, false}, {testutil.BusinessID, true}} {
		if err := repo.AddProjectMember(ctx, domain.AddProjectMemberInput{
			ProjectID: bucketID, BusinessID: tc.businessID, UserID: memberID, Role: "member",
		}); (err == nil) != tc.allowed {
			t.Errorf("add with business %d: err = %v, want allowed %v", tc.businessID, err, tc.allowed)
		}
	}
	for _, tc := range []struct {
		businessID int64
		allowed    bool
	}{{ownerID, false}, {testutil.OtherBusinessID, false}, {testutil.BusinessID, true}} {
		if err := repo.UpdateProjectMemberRole(ctx, domain.UpdateProjectMemberRoleInput{
			ProjectID: bucketID, BusinessID: tc.businessID, UserID: memberID, Role: "viewer",
		}); (err == nil) != tc.allowed {
			t.Errorf("role change with business %d: err = %v, want allowed %v", tc.businessID, err, tc.allowed)
		}
		if err := repo.RemoveProjectMember(ctx, domain.RemoveProjectMemberInput{
			ProjectID: bucketID, BusinessID: tc.businessID, UserID: memberID,
		}); (err == nil) != tc.allowed {
			t.Errorf("remove with business %d: err = %v, want allowed %v", tc.businessID, err, tc.allowed)
		}
	}
}
