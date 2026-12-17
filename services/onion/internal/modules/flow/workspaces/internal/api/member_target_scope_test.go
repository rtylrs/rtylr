package api_test

import (
	"context"
	"fmt"
	"net/http"
	"testing"

	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	flowprojectv1 "github.com/voxire/voxie/gen/go/flow/project/v1"
	flowprojectv2 "github.com/voxire/voxie/gen/go/flow/project/v2"
	flowworkspacev1 "github.com/voxire/voxie/gen/go/flow/workspace/v1"
)

func httpStatus(err error) int {
	if coded, ok := err.(interface{ HTTPStatusCode() int }); ok {
		return coded.HTTPStatusCode()
	}
	return 0
}

func scopeEmail(userID int64) string {
	return fmt.Sprintf("integration-test-%d@test.local", userID)
}

func (f *scopeFixture) projectOwner(t *testing.T) int64 {
	t.Helper()
	var ownerID int64
	if err := f.db.QueryRowContext(context.Background(), "SELECT owner_id FROM flow_projects WHERE id = ?", f.projectID).Scan(&ownerID); err != nil {
		t.Fatalf("read owner: %v", err)
	}
	return ownerID
}

// memberTargetOperations put a person on the project or workspace, or hand the
// project to them.
func memberTargetOperations() map[string]func(ctx context.Context, f *scopeFixture, userID int64) error {
	return map[string]func(ctx context.Context, f *scopeFixture, userID int64) error{
		"v1 AddProjectMember": func(ctx context.Context, f *scopeFixture, userID int64) error {
			_, err := f.projectV1.AddProjectMember(ctx, &flowprojectv1.AddProjectMemberRequest{ProjectId: &f.projectID, UserId: &userID, Role: "viewer"})
			return err
		},
		"v2 AddProjectMember": func(ctx context.Context, f *scopeFixture, userID int64) error {
			_, err := f.projectV2.AddProjectMember(ctx, &flowprojectv2.AddProjectMemberRequest{ProjectId: &f.projectID, UserId: &userID, Role: "viewer"})
			return err
		},
		"v1 InviteProjectMember": func(ctx context.Context, f *scopeFixture, userID int64) error {
			_, err := f.projectV1.InviteProjectMember(ctx, &flowprojectv1.InviteProjectMemberRequest{ProjectId: &f.projectID, Email: scopeEmail(userID), Role: "viewer"})
			return err
		},
		"v2 InviteProjectMember": func(ctx context.Context, f *scopeFixture, userID int64) error {
			_, err := f.projectV2.InviteProjectMember(ctx, &flowprojectv2.InviteProjectMemberRequest{ProjectId: &f.projectID, Email: scopeEmail(userID), Role: "viewer"})
			return err
		},
		"v1 TransferProjectOwnership": func(ctx context.Context, f *scopeFixture, userID int64) error {
			_, err := f.projectV1.TransferProjectOwnership(ctx, &flowprojectv1.TransferProjectOwnershipRequest{ProjectId: &f.projectID, NewOwnerId: &userID})
			return err
		},
		"v2 TransferProjectOwnership": func(ctx context.Context, f *scopeFixture, userID int64) error {
			_, err := f.projectV2.TransferProjectOwnership(ctx, &flowprojectv2.TransferProjectOwnershipRequest{ProjectId: &f.projectID, NewOwnerId: &userID})
			return err
		},
		"v1 AddWorkspaceMember": func(ctx context.Context, f *scopeFixture, userID int64) error {
			_, err := f.workspaceV1.AddWorkspaceMember(ctx, &flowworkspacev1.AddWorkspaceMemberRequest{WorkspaceId: &f.workspaceID, UserId: &userID, Role: "viewer"})
			return err
		},
	}
}

// Only people of the active business can be put on its projects. Someone who
// has an account elsewhere gets the answer an unknown person gets.
func TestWorkMembersBelongToTheActiveBusiness(t *testing.T) {
	const unknown int64 = 930999
	shared := newScopeFixture(t)
	asOwner := scopeCtx(scopeOwnerA, scopeBusinessA)
	for name, run := range memberTargetOperations() {
		t.Run(name, func(t *testing.T) {
			f := shared.seed(t)
			before := f.state(t)
			missing := run(asOwner, f, unknown)
			if httpStatus(missing) != http.StatusNotFound {
				t.Errorf("unknown person: %v (status %d), want 404", missing, httpStatus(missing))
			}
			outside := run(asOwner, f, scopeAdminB)
			if outside == nil || missing == nil || outside.Error() != missing.Error() || httpStatus(outside) != httpStatus(missing) {
				t.Errorf("person of another business: %v (status %d), an unknown person answers %v", outside, httpStatus(outside), missing)
			}
			if after := f.state(t); after != before || f.projectOwner(t) != scopeOwnerA {
				t.Errorf("refused calls changed the project:\nbefore %s\nafter  %s", before, after)
			}
			if err := run(asOwner, f, scopeInvitee); err != nil {
				t.Errorf("colleague: %v", err)
			}
		})
	}
}

// Transferring a project is its owner's decision, and a refusal says so.
func TestTransferProjectOwnershipIsTheOwners(t *testing.T) {
	f := newScopeFixture(t).seed(t)
	ops := memberTargetOperations()
	for _, name := range []string{"v1 TransferProjectOwnership", "v2 TransferProjectOwnership"} {
		for _, userID := range []int64{scopeAdminA, scopeLeadA, scopeMemberA, scopeViewerA, scopeInvitee} {
			if err := ops[name](scopeCtx(userID, scopeBusinessA), f, scopeMemberA); err == nil {
				t.Errorf("%s by user %d reported success", name, userID)
			}
		}
	}
	if got := f.projectOwner(t); got != scopeOwnerA {
		t.Fatalf("owner = %d, want %d", got, scopeOwnerA)
	}
	if err := ops["v2 TransferProjectOwnership"](scopeCtx(scopeOwnerA, scopeBusinessA), f, scopeMemberA); err != nil || f.projectOwner(t) != scopeMemberA {
		t.Fatalf("transfer by the owner: err = %v, owner = %d", err, f.projectOwner(t))
	}
}

// Someone who does not own the project gets one answer, whoever they name.
func TestTransferProjectOwnershipRefusesBeforeItLooksAtThePerson(t *testing.T) {
	f := newScopeFixture(t).seed(t)
	ops := memberTargetOperations()
	ctx := scopeCtx(scopeMemberA, scopeBusinessA)
	for _, name := range []string{"v1 TransferProjectOwnership", "v2 TransferProjectOwnership"} {
		for _, target := range []int64{scopeInvitee, scopeAdminB, 930999} {
			assertPermissionDenied(t, ops[name](ctx, f, target), fmt.Sprintf("%s to user %d", name, target))
		}
	}
}

// Handing a project to the person who already owns it changes nothing.
func TestTransferProjectOwnershipToTheOwner(t *testing.T) {
	f := newScopeFixture(t).seed(t)
	ops := memberTargetOperations()
	for _, name := range []string{"v1 TransferProjectOwnership", "v2 TransferProjectOwnership"} {
		if err := ops[name](scopeCtx(scopeOwnerA, scopeBusinessA), f, scopeOwnerA); err != nil {
			t.Errorf("%s: %v", name, err)
		}
	}
	if got := f.projectOwner(t); got != scopeOwnerA {
		t.Errorf("owner = %d, want %d", got, scopeOwnerA)
	}
}

// Older projects take their workspace's business. A transfer reads them that
// way, and the project stays in the business under its new owner.
func TestTransferProjectOwnershipOfAnOlderProject(t *testing.T) {
	shared := newScopeFixture(t)
	for name, row := range map[string]struct {
		businessID int64
		personal   bool
	}{
		"no business recorded":           {0, false},
		"owner recorded as the business": {scopeOwnerA, true},
	} {
		t.Run(name, func(t *testing.T) {
			f := shared.seed(t)
			if _, err := f.db.Exec("UPDATE flow_projects SET business_id = ?, is_personal = ?, workspace_id = ? WHERE id = ?", row.businessID, row.personal, f.workspaceID, f.projectID); err != nil {
				t.Fatal(err)
			}
			transfer := memberTargetOperations()["v2 TransferProjectOwnership"]
			if err := transfer(scopeCtx(scopeOwnerB, scopeBusinessB), f, scopeAdminB); err == nil {
				t.Error("another business transferred the project")
			}
			if err := transfer(scopeCtx(scopeOwnerA, scopeBusinessA), f, scopeMemberA); err != nil || f.projectOwner(t) != scopeMemberA {
				t.Fatalf("transfer: err = %v, owner = %d", err, f.projectOwner(t))
			}
			if err := transfer(scopeCtx(scopeMemberA, scopeBusinessA), f, scopeOwnerA); err != nil || f.projectOwner(t) != scopeOwnerA {
				t.Errorf("transfer back: err = %v, owner = %d", err, f.projectOwner(t))
			}
		})
	}
}

// Inviting takes the permission adding takes.
func TestInviteProjectMemberTakesTheAssignPermission(t *testing.T) {
	f := newScopeFixture(t).seed(t)
	ctx := authPkg.WithAuthUser(context.Background(), &authPkg.AuthUser{
		UserID: scopeLeadA, BusinessID: scopeBusinessA,
		EffectiveAccess: &authorization.EffectiveAccess{
			BusinessID: scopeBusinessA,
			Apps: []authorization.EffectiveAppAccess{{
				AppID: authorization.AppFlow, Licensed: true, HasAccess: true,
				Permissions: []string{"flow:projects:view"},
				PermissionScopes: map[string][]authorization.Scope{
					"flow:projects:view": {{Type: "flow_project", ID: "1"}},
				},
			}},
		},
	})
	ops := memberTargetOperations()
	for _, name := range []string{"v1 InviteProjectMember", "v2 InviteProjectMember", "v2 AddProjectMember"} {
		assertPermissionDenied(t, ops[name](ctx, f, scopeInvitee), name)
		if err := ops[name](scopeCtx(scopeLeadA, scopeBusinessA), f, scopeInvitee); err != nil {
			t.Errorf("%s with the permission: %v", name, err)
		}
	}
}
