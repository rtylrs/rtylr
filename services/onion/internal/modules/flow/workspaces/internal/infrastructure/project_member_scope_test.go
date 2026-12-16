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
	for _, newRole := range []string{"member", "member", "viewer"} {
		if err := add(testutil.BusinessID, newRole); err != nil || role() != newRole {
			t.Errorf("add as %s: err = %v, role = %q", newRole, err, role())
		}
	}
	if err := repo.UpdateProjectMemberRole(ctx, domain.UpdateProjectMemberRoleInput{
		ProjectID: projectID, BusinessID: testutil.OtherBusinessID, UserID: memberID, Role: "admin",
	}); err != nil || role() != "viewer" {
		t.Errorf("role change from another business: err = %v, role = %q", err, role())
	}
	if err := repo.RemoveProjectMember(ctx, domain.RemoveProjectMemberInput{
		ProjectID: projectID, BusinessID: testutil.OtherBusinessID, UserID: memberID,
	}); err != nil || role() != "viewer" {
		t.Errorf("remove from another business: err = %v, role = %q", err, role())
	}
	if err := repo.UpdateProjectMemberRole(ctx, domain.UpdateProjectMemberRoleInput{
		ProjectID: projectID, BusinessID: testutil.BusinessID, UserID: memberID, Role: "admin",
	}); err != nil || role() != "admin" {
		t.Errorf("role change: err = %v, role = %q", err, role())
	}
	if err := repo.RemoveProjectMember(ctx, domain.RemoveProjectMemberInput{
		ProjectID: projectID, BusinessID: testutil.BusinessID, UserID: memberID,
	}); err != nil || role() != "" {
		t.Errorf("remove: err = %v, role = %q", err, role())
	}
}
