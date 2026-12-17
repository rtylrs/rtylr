package api_test

import (
	"context"
	"database/sql"
	"fmt"
	"testing"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/api"
	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/application"
	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/infrastructure"
	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/testsupport"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/hubprofile"
	"github.com/voxire/onion/internal/testutil"
	flowmilestonev1 "github.com/voxire/voxie/gen/go/flow/milestone/v1"
	flowmilestonev2 "github.com/voxire/voxie/gen/go/flow/milestone/v2"
	flowprojectv1 "github.com/voxire/voxie/gen/go/flow/project/v1"
	flowprojectv2 "github.com/voxire/voxie/gen/go/flow/project/v2"
	flowtaskv1 "github.com/voxire/voxie/gen/go/flow/task/v1"
	flowtaskv2 "github.com/voxire/voxie/gen/go/flow/task/v2"
	flowworkspacev1 "github.com/voxire/voxie/gen/go/flow/workspace/v1"
)

// Two businesses. Every resource in these tests belongs to business A.
const (
	scopeBusinessA int64 = 930100
	scopeBusinessB int64 = 930200

	scopeOwnerA  int64 = 930101 // owner of A, its workspace and its project
	scopeAdminA  int64 = 930102 // admin of A, on no project
	scopeLeadA   int64 = 930103 // project role admin
	scopeMemberA int64 = 930104 // project role member
	scopeViewerA int64 = 930105 // project role viewer
	scopeOwnerB  int64 = 930201
	scopeAdminB  int64 = 930202
	scopeStrayB  int64 = 930203 // member of B, with leftover admin rows in A
	scopeBoth    int64 = 930301 // project member in A, admin in B
	scopeInvitee int64 = 930401 // account used as the target of member changes
	scopeRosterA int64 = 930402 // role member on the workspace, no project row
	scopeUnknown int64 = 930999 // an id nobody has
)

// scopeProfiles answers like the central resolver: a role inside each business
// the user belongs to, "not in this business" for any other account, and "not
// found" for an id nobody has.
type scopeProfiles struct{}

func (scopeProfiles) GetProfile(_ context.Context, userID, businessID int64) (hubprofile.Profile, error) {
	var access authorization.EffectiveAccess
	switch {
	case businessID == scopeBusinessA && userID == scopeOwnerA, businessID == scopeBusinessB && userID == scopeOwnerB:
		access.IsOwner = true
	case businessID == scopeBusinessA && userID == scopeAdminA,
		businessID == scopeBusinessB && (userID == scopeAdminB || userID == scopeBoth):
		access.IsAdmin = true
	case businessID == scopeBusinessA && (userID == scopeLeadA || userID == scopeMemberA || userID == scopeViewerA || userID == scopeBoth || userID == scopeInvitee || userID == scopeRosterA):
	case businessID == scopeBusinessB && userID == scopeStrayB:
	case userID == scopeUnknown:
		return hubprofile.Profile{}, hubprofile.ErrUserNotFound
	default:
		return hubprofile.Profile{}, fmt.Errorf("%w: permission denied", hubprofile.ErrNotInBusiness)
	}
	return hubprofile.Profile{EffectiveAccess: &access}, nil
}

type scopeFixture struct {
	db      *sql.DB
	repo    *infrastructure.Repository
	service *application.Service

	projectV1   *api.ProjectAPI
	projectV2   *api.ProjectAPIV2
	taskV1      *api.TaskAPI
	taskV2      *api.TaskAPIV2
	milestoneV1 *api.MilestoneAPI
	milestoneV2 *api.MilestoneAPIV2
	workspaceV1 *api.WorkspaceAPI

	workspaceID, projectID, columnID, taskID, milestoneID int64
	commentID, attachmentID, timeLogID                    int64
}

func scopeExec(t *testing.T, db *sql.DB, query string, args ...any) int64 {
	t.Helper()
	res, err := db.ExecContext(context.Background(), query, args...)
	if err != nil {
		t.Fatalf("seed %q: %v", query, err)
	}
	id, err := res.LastInsertId()
	if err != nil {
		t.Fatalf("seed id %q: %v", query, err)
	}
	return id
}

// newScopeFixture creates the two businesses and the handlers. Creating and
// removing a business is slow, so a test does it once and calls seed per case.
func newScopeFixture(t *testing.T) *scopeFixture {
	t.Helper()
	db := testutil.OpenDB(t)
	ctx := context.Background()
	testutil.GrantBusinessAccess(t, db, scopeBusinessA, scopeOwnerA, scopeAdminA, scopeLeadA, scopeMemberA, scopeViewerA, scopeBoth, scopeInvitee, scopeRosterA)
	testutil.GrantBusinessAccess(t, db, scopeBusinessB, scopeOwnerB, scopeAdminB, scopeStrayB, scopeBoth)

	repo := testsupport.NewRepository(db)
	svc := application.NewService(ctx, testsupport.NewRepository(db))
	svc.SetHubProfileResolver(scopeProfiles{})
	return &scopeFixture{
		db: db, repo: repo, service: svc,
		projectV1: api.NewProjectAPI(svc), projectV2: api.NewProjectAPIV2(svc),
		taskV1: api.NewTaskAPI(svc), taskV2: api.NewTaskAPIV2(svc),
		milestoneV1: api.NewMilestoneAPI(svc), milestoneV2: api.NewMilestoneAPIV2(svc),
		workspaceV1: api.NewWorkspaceAPI(svc),
	}
}

// seed returns the fixture with a fresh project in business A.
func (shared *scopeFixture) seed(t *testing.T) *scopeFixture {
	t.Helper()
	ctx := context.Background()
	copied := *shared
	f := &copied
	db, repo := f.db, f.repo

	f.workspaceID = scopeExec(t, db, `INSERT INTO flow_workspaces (owner_id, business_id, name, created_by) VALUES (?, ?, 'Scope', ?)`,
		scopeOwnerA, scopeBusinessA, scopeOwnerA)
	f.projectID = scopeExec(t, db, `INSERT INTO flow_projects (workspace_id, owner_id, business_id, name, visibility, created_by) VALUES (?, ?, ?, 'Scope', 'private', ?)`,
		f.workspaceID, scopeOwnerA, scopeBusinessA, scopeOwnerA)
	for userID, role := range map[int64]string{
		scopeOwnerA: "admin", scopeLeadA: "admin", scopeMemberA: "member",
		scopeViewerA: "viewer", scopeBoth: "member", scopeStrayB: "admin",
	} {
		scopeExec(t, db, `INSERT INTO flow_project_members (project_id, user_id, role) VALUES (?, ?, ?)`, f.projectID, userID, role)
	}
	scopeExec(t, db, `INSERT INTO flow_workspace_members (workspace_id, user_id, role) VALUES (?, ?, 'admin')`, f.workspaceID, scopeStrayB)
	f.columnID = scopeExec(t, db, `INSERT INTO flow_statuses (business_id, project_id, name, bucket, legacy_status, color, sort_order, is_default, created_by)
VALUES (?, ?, 'Doing', 'active', 'in_progress', '#111111', 9, FALSE, ?)`, scopeBusinessA, f.projectID, scopeOwnerA)
	taskID, err := repo.CreateTask(ctx, domain.TaskInput{
		ProjectID: f.projectID, WorkspaceID: f.workspaceID, OwnerID: scopeOwnerA,
		BusinessID: scopeBusinessA, Title: "Scope task", ReporterID: scopeOwnerA,
	})
	if err != nil {
		t.Fatalf("CreateTask: %v", err)
	}
	f.taskID = taskID
	f.milestoneID = scopeExec(t, db, `INSERT INTO flow_milestones (owner_id, business_id, project_id, workspace_id, name, due_date, created_by) VALUES (?, ?, ?, ?, 'Launch', '2026-12-31', ?)`,
		scopeOwnerA, scopeBusinessA, f.projectID, f.workspaceID, scopeOwnerA)
	f.commentID = scopeExec(t, db, `INSERT INTO flow_task_comments (task_id, user_id, content) VALUES (?, ?, 'note')`, f.taskID, scopeOwnerA)
	f.attachmentID = scopeExec(t, db, `INSERT INTO flow_task_attachments (task_id, owner_id, business_id, name, url, uploaded_by) VALUES (?, ?, ?, 'plan.pdf', 'https://example.test/plan.pdf', ?)`,
		f.taskID, scopeOwnerA, scopeBusinessA, scopeOwnerA)
	f.timeLogID = scopeExec(t, db, `INSERT INTO flow_time_logs (owner_id, business_id, task_id, user_id, duration_minutes) VALUES (?, ?, ?, ?, 30)`,
		scopeOwnerA, scopeBusinessA, f.taskID, scopeOwnerA)

	t.Cleanup(func() {
		for _, stmt := range []string{
			"DELETE c FROM flow_task_comments c JOIN flow_tasks t ON t.id = c.task_id WHERE t.project_id = ?",
			"DELETE a FROM flow_task_attachments a JOIN flow_tasks t ON t.id = a.task_id WHERE t.project_id = ?",
			"DELETE l FROM flow_time_logs l JOIN flow_tasks t ON t.id = l.task_id WHERE t.project_id = ?",
			"DELETE a FROM flow_task_activity a JOIN flow_tasks t ON t.id = a.task_id WHERE t.project_id = ?",
			"DELETE FROM flow_milestones WHERE project_id = ?",
			"DELETE FROM flow_tasks WHERE project_id = ?",
			"DELETE FROM flow_statuses WHERE project_id = ?",
			"DELETE FROM flow_project_members WHERE project_id = ?",
			"DELETE FROM flow_projects WHERE id = ?",
		} {
			if _, err := db.ExecContext(ctx, stmt, f.projectID); err != nil {
				t.Errorf("cleanup %q: %v", stmt, err)
			}
		}
		_, _ = db.ExecContext(ctx, "DELETE FROM flow_workspace_members WHERE workspace_id = ?", f.workspaceID)
		_, _ = db.ExecContext(ctx, "DELETE FROM flow_workspaces WHERE id = ?", f.workspaceID)
	})
	return f
}

// scopeCtx is an authenticated request from userID with businessID active.
func scopeCtx(userID, businessID int64) context.Context {
	permissions := []string{
		"flow:projects:view", "flow:projects:create", "flow:projects:edit", "flow:projects:assign",
		"flow:tasks:view", "flow:tasks:create", "flow:tasks:edit", "flow:tasks:assign",
		"flow:team:manage", "flow:managers:manage",
	}
	scopes := make(map[string][]authorization.Scope, len(permissions))
	for _, permission := range permissions {
		scopes[permission] = []authorization.Scope{{Type: "flow_project", ID: "1"}}
	}
	return authPkg.WithAuthUser(context.Background(), &authPkg.AuthUser{
		UserID: userID, BusinessID: businessID,
		EffectiveAccess: &authorization.EffectiveAccess{
			BusinessID: businessID,
			Apps: []authorization.EffectiveAppAccess{{
				AppID: authorization.AppFlow, Licensed: true, HasAccess: true,
				Permissions: permissions, PermissionScopes: scopes,
			}},
		},
	})
}

type scopeOperation struct {
	name string
	run  func(ctx context.Context, f *scopeFixture) error
}

// state is everything an operation here could change, so a refused call can be
// shown to have changed nothing.
func (f *scopeFixture) state(t *testing.T) string {
	t.Helper()
	var state string
	err := f.db.QueryRowContext(context.Background(), `SELECT CONCAT_WS('|',
  (SELECT GROUP_CONCAT(user_id, role ORDER BY user_id) FROM flow_project_members WHERE project_id = ?),
  (SELECT GROUP_CONCAT(user_id, role ORDER BY user_id) FROM flow_workspace_members WHERE workspace_id = ?),
  (SELECT GROUP_CONCAT(id, name ORDER BY id) FROM flow_statuses WHERE project_id = ?),
  (SELECT GROUP_CONCAT(id, title, COALESCE(section_id, 0) ORDER BY id) FROM flow_tasks WHERE project_id = ?),
  (SELECT GROUP_CONCAT(id, name ORDER BY id) FROM flow_milestones WHERE project_id = ?),
  (SELECT GROUP_CONCAT(id, content ORDER BY id) FROM flow_task_comments WHERE task_id = ?),
  (SELECT GROUP_CONCAT(id ORDER BY id) FROM flow_task_attachments WHERE task_id = ?),
  (SELECT GROUP_CONCAT(id ORDER BY id) FROM flow_time_logs WHERE task_id = ?))`,
		f.projectID, f.workspaceID, f.projectID, f.projectID, f.projectID, f.taskID, f.taskID, f.taskID).Scan(&state)
	if err != nil {
		t.Fatalf("read state: %v", err)
	}
	return state
}

// missing is the fixture with ids that no row has.
func (f *scopeFixture) missing() *scopeFixture {
	const none int64 = 1 << 50
	m := *f
	m.workspaceID, m.projectID, m.columnID, m.taskID, m.milestoneID = none, none, none, none, none
	m.commentID, m.attachmentID, m.timeLogID = none, none, none
	return &m
}

func scopeOperations() []scopeOperation {
	target := scopeInvitee
	inviteeEmail := fmt.Sprintf("integration-test-%d@test.local", scopeInvitee)
	minutes := int64(5)
	return []scopeOperation{
		{"v2 ListProjectMembers", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.projectV2.ListProjectMembers(ctx, &flowprojectv2.ListProjectMembersRequest{ProjectId: &f.projectID})
			return err
		}},
		{"v2 AddProjectMember", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.projectV2.AddProjectMember(ctx, &flowprojectv2.AddProjectMemberRequest{ProjectId: &f.projectID, UserId: &target, Role: "admin"})
			return err
		}},
		{"v2 RemoveProjectMember", func(ctx context.Context, f *scopeFixture) error {
			member := scopeMemberA
			_, err := f.projectV2.RemoveProjectMember(ctx, &flowprojectv2.RemoveProjectMemberRequest{ProjectId: &f.projectID, UserId: &member})
			return err
		}},
		{"v2 UpdateProjectMemberRole", func(ctx context.Context, f *scopeFixture) error {
			member := scopeMemberA
			_, err := f.projectV2.UpdateProjectMemberRole(ctx, &flowprojectv2.UpdateProjectMemberRoleRequest{ProjectId: &f.projectID, UserId: &member, Role: "viewer"})
			return err
		}},
		{"v2 InviteProjectMember", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.projectV2.InviteProjectMember(ctx, &flowprojectv2.InviteProjectMemberRequest{ProjectId: &f.projectID, Email: inviteeEmail, Role: "admin"})
			return err
		}},
		{"v2 ListProjectColumns", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.projectV2.ListProjectColumns(ctx, &flowprojectv2.ListProjectColumnsRequest{ProjectId: &f.projectID})
			return err
		}},
		{"v2 CreateProjectColumn", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.projectV2.CreateProjectColumn(ctx, &flowprojectv2.CreateProjectColumnRequest{ProjectId: &f.projectID, Name: "Added"})
			return err
		}},
		{"v2 UpdateProjectColumn", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.projectV2.UpdateProjectColumn(ctx, &flowprojectv2.UpdateProjectColumnRequest{Id: f.columnID, Name: "Renamed"})
			return err
		}},
		{"v2 DeleteProjectColumn", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.projectV2.DeleteProjectColumn(ctx, &flowprojectv2.DeleteProjectColumnRequest{Id: f.columnID})
			return err
		}},
		{"v2 MoveTaskToColumn", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.projectV2.MoveTaskToColumn(ctx, &flowprojectv2.MoveTaskToColumnRequest{TaskId: &f.taskID, ColumnId: f.columnID})
			return err
		}},
		{"v2 GetTaskDetail", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.taskV2.GetTaskDetail(ctx, &flowtaskv2.GetTaskDetailRequest{Id: f.taskID})
			return err
		}},
		{"v2 UpdateTask", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.taskV2.UpdateTask(ctx, &flowtaskv2.UpdateTaskRequest{Id: f.taskID, Body: &flowtaskv2.UpdateTaskBody{Title: "Renamed"}})
			return err
		}},
		{"v2 CreateSubtask", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.taskV2.CreateSubtask(ctx, &flowtaskv2.CreateSubtaskRequest{ParentTaskId: &f.taskID, Title: "Step"})
			return err
		}},
		{"v2 GetSubtasks", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.taskV2.GetSubtasks(ctx, &flowtaskv2.GetSubtasksRequest{TaskId: f.taskID})
			return err
		}},
		{"v2 GetTaskActivity", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.taskV2.GetTaskActivity(ctx, &flowtaskv2.GetTaskActivityRequest{TaskId: f.taskID})
			return err
		}},
		{"v2 AddComment", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.taskV2.AddComment(ctx, &flowtaskv2.AddCommentRequest{TaskId: f.taskID, Content: "hello"})
			return err
		}},
		{"v2 UpdateComment", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.taskV2.UpdateComment(ctx, &flowtaskv2.UpdateCommentRequest{Id: f.commentID, Content: "edited"})
			return err
		}},
		{"v2 DeleteComment", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.taskV2.DeleteComment(ctx, &flowtaskv2.DeleteCommentRequest{Id: f.commentID})
			return err
		}},
		{"v2 CreateAttachment", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.taskV2.CreateAttachment(ctx, &flowtaskv2.CreateAttachmentRequest{TaskId: f.taskID, Name: "a.txt", Url: "https://example.test/a.txt"})
			return err
		}},
		{"v2 GetAttachments", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.taskV2.GetAttachments(ctx, &flowtaskv2.GetAttachmentsRequest{TaskId: f.taskID})
			return err
		}},
		{"v2 DeleteAttachment", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.taskV2.DeleteAttachment(ctx, &flowtaskv2.DeleteAttachmentRequest{Id: f.attachmentID})
			return err
		}},
		{"v2 CreateTimeLog", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.taskV2.CreateTimeLog(ctx, &flowtaskv2.CreateTimeLogRequest{TaskId: f.taskID, DurationMinutes: &minutes})
			return err
		}},
		{"v2 GetTimeLogs", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.taskV2.GetTimeLogs(ctx, &flowtaskv2.GetTimeLogsRequest{TaskId: f.taskID})
			return err
		}},
		{"v2 DeleteTimeLog", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.taskV2.DeleteTimeLog(ctx, &flowtaskv2.DeleteTimeLogRequest{Id: f.timeLogID})
			return err
		}},
		{"v2 CreateMilestone", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.milestoneV2.CreateMilestone(ctx, &flowmilestonev2.CreateMilestoneRequest{ProjectId: &f.projectID, Name: "Beta", TargetDate: "2026-12-30"})
			return err
		}},
		{"v2 UpdateMilestone", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.milestoneV2.UpdateMilestone(ctx, &flowmilestonev2.UpdateMilestoneRequest{Id: f.milestoneID, Name: "Renamed"})
			return err
		}},
		{"v2 DeleteMilestone", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.milestoneV2.DeleteMilestone(ctx, &flowmilestonev2.DeleteMilestoneRequest{Id: f.milestoneID})
			return err
		}},

		{"v1 ListProjectMembers", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.projectV1.ListProjectMembers(ctx, &flowprojectv1.ListProjectMembersRequest{ProjectId: &f.projectID})
			return err
		}},
		{"v1 AddProjectMember", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.projectV1.AddProjectMember(ctx, &flowprojectv1.AddProjectMemberRequest{ProjectId: &f.projectID, UserId: &target, Role: "admin"})
			return err
		}},
		{"v1 RemoveProjectMember", func(ctx context.Context, f *scopeFixture) error {
			member := scopeMemberA
			_, err := f.projectV1.RemoveProjectMember(ctx, &flowprojectv1.RemoveProjectMemberRequest{ProjectId: &f.projectID, UserId: &member})
			return err
		}},
		{"v1 UpdateProjectMemberRole", func(ctx context.Context, f *scopeFixture) error {
			member := scopeMemberA
			_, err := f.projectV1.UpdateProjectMemberRole(ctx, &flowprojectv1.UpdateProjectMemberRoleRequest{ProjectId: &f.projectID, UserId: &member, Role: "viewer"})
			return err
		}},
		{"v1 InviteProjectMember", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.projectV1.InviteProjectMember(ctx, &flowprojectv1.InviteProjectMemberRequest{ProjectId: &f.projectID, Email: inviteeEmail, Role: "admin"})
			return err
		}},
		{"v1 ListProjectColumns", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.projectV1.ListProjectColumns(ctx, &flowprojectv1.ListProjectColumnsRequest{ProjectId: &f.projectID})
			return err
		}},
		{"v1 CreateProjectColumn", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.projectV1.CreateProjectColumn(ctx, &flowprojectv1.CreateProjectColumnRequest{ProjectId: &f.projectID, WorkspaceId: f.workspaceID, Name: "Added"})
			return err
		}},
		{"v1 UpdateProjectColumn", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.projectV1.UpdateProjectColumn(ctx, &flowprojectv1.UpdateProjectColumnRequest{Id: f.columnID, Name: "Renamed"})
			return err
		}},
		{"v1 DeleteProjectColumn", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.projectV1.DeleteProjectColumn(ctx, &flowprojectv1.DeleteProjectColumnRequest{Id: f.columnID})
			return err
		}},
		{"v1 MoveTaskToColumn", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.projectV1.MoveTaskToColumn(ctx, &flowprojectv1.MoveTaskToColumnRequest{TaskId: &f.taskID, ColumnId: f.columnID})
			return err
		}},
		{"v1 ListTasks", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.taskV1.ListTasks(ctx, &flowtaskv1.ListTasksRequest{ProjectId: &f.projectID})
			return err
		}},
		{"v1 GetTaskDetail", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.taskV1.GetTaskDetail(ctx, &flowtaskv1.GetTaskDetailRequest{Id: f.taskID})
			return err
		}},
		{"v1 AddComment", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.taskV1.AddComment(ctx, &flowtaskv1.AddCommentRequest{TaskId: f.taskID, Content: "hello"})
			return err
		}},
		{"v1 CreateSubtask", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.taskV1.CreateSubtask(ctx, &flowtaskv1.CreateSubtaskRequest{ParentTaskId: &f.taskID, Title: "Step"})
			return err
		}},
		{"v1 GetSubtasks", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.taskV1.GetSubtasks(ctx, &flowtaskv1.GetSubtasksRequest{TaskId: f.taskID})
			return err
		}},
		{"v1 GetTaskActivity", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.taskV1.GetTaskActivity(ctx, &flowtaskv1.GetTaskActivityRequest{TaskId: f.taskID})
			return err
		}},
		{"v1 GetTimeLogs", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.taskV1.GetTimeLogs(ctx, &flowtaskv1.GetTimeLogsRequest{TaskId: f.taskID})
			return err
		}},
		{"v1 GetAttachments", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.taskV1.GetAttachments(ctx, &flowtaskv1.GetAttachmentsRequest{TaskId: f.taskID})
			return err
		}},
		{"v1 CreateMilestone", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.milestoneV1.CreateMilestone(ctx, &flowmilestonev1.CreateMilestoneRequest{ProjectId: f.projectID, WorkspaceId: f.workspaceID, Name: "Beta", TargetDate: "2026-12-30"})
			return err
		}},
		{"v1 UpdateMilestone", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.milestoneV1.UpdateMilestone(ctx, &flowmilestonev1.UpdateMilestoneRequest{Id: f.milestoneID, Name: "Renamed"})
			return err
		}},
		{"v1 AddWorkspaceMember", func(ctx context.Context, f *scopeFixture) error {
			_, err := f.workspaceV1.AddWorkspaceMember(ctx, &flowworkspacev1.AddWorkspaceMemberRequest{WorkspaceId: &f.workspaceID, UserId: &target, Role: "admin"})
			return err
		}},
		{"v1 RemoveWorkspaceMember", func(ctx context.Context, f *scopeFixture) error {
			member := scopeStrayB
			_, err := f.workspaceV1.RemoveWorkspaceMember(ctx, &flowworkspacev1.RemoveWorkspaceMemberRequest{WorkspaceId: &f.workspaceID, UserId: &member})
			return err
		}},
		{"v1 UpdateWorkspaceMemberRole", func(ctx context.Context, f *scopeFixture) error {
			member := scopeStrayB
			_, err := f.workspaceV1.UpdateWorkspaceMemberRole(ctx, &flowworkspacev1.UpdateWorkspaceMemberRoleRequest{WorkspaceId: &f.workspaceID, UserId: &member, Role: "viewer"})
			return err
		}},
	}
}

// TestWorkHandlersStayInsideTheActiveBusiness runs every operation against
// business A's project. Nobody acting in business B gets through, whatever they
// hold there or whatever row they have in A: the answer is the one a missing id
// gets, and nothing changes. The project's own owner then does it.
func TestWorkHandlersStayInsideTheActiveBusiness(t *testing.T) {
	outsiders := []struct {
		name   string
		userID int64
	}{
		{"owner of B", scopeOwnerB},
		{"admin of B", scopeAdminB},
		{"member of B with rows in A", scopeStrayB},
		{"user of both with B active", scopeBoth},
	}
	shared := newScopeFixture(t)
	for _, op := range scopeOperations() {
		t.Run(op.name, func(t *testing.T) {
			f := shared.seed(t)
			before := f.state(t)
			missing := op.run(scopeCtx(scopeOwnerA, scopeBusinessA), f.missing())
			if missing == nil {
				t.Fatal("a missing id was accepted")
			}
			for _, outsider := range outsiders {
				err := op.run(scopeCtx(outsider.userID, scopeBusinessB), f)
				if err == nil {
					t.Errorf("%s: allowed", outsider.name)
				} else if err.Error() != missing.Error() {
					t.Errorf("%s: answered %q, a missing id answers %q", outsider.name, err, missing)
				}
			}
			if after := f.state(t); after != before {
				t.Errorf("refused calls changed the project:\nbefore %s\nafter  %s", before, after)
			}
			if err := op.run(scopeCtx(scopeOwnerA, scopeBusinessA), f); err != nil {
				t.Errorf("owner of A in their own project: %v", err)
			}
		})
	}
}

// Someone who belongs to both businesses works in A while A is active.
func TestWorkHandlersFollowTheActiveBusiness(t *testing.T) {
	f := newScopeFixture(t).seed(t)
	inA := scopeCtx(scopeBoth, scopeBusinessA)
	if _, err := f.taskV2.GetTaskDetail(inA, &flowtaskv2.GetTaskDetailRequest{Id: f.taskID}); err != nil {
		t.Errorf("read a task with A active: %v", err)
	}
	if _, err := f.taskV2.AddComment(inA, &flowtaskv2.AddCommentRequest{TaskId: f.taskID, Content: "hello"}); err != nil {
		t.Errorf("comment with A active: %v", err)
	}
}

// Creating a milestone takes the member role, like every other project write.
func TestCreateMilestoneTakesTheMemberRole(t *testing.T) {
	f := newScopeFixture(t).seed(t)
	create := func(userID int64) error {
		_, err := f.milestoneV2.CreateMilestone(scopeCtx(userID, scopeBusinessA),
			&flowmilestonev2.CreateMilestoneRequest{ProjectId: &f.projectID, Name: "Beta", TargetDate: "2026-12-30"})
		return err
	}
	for _, userID := range []int64{scopeOwnerA, scopeAdminA, scopeLeadA, scopeMemberA} {
		if err := create(userID); err != nil {
			t.Errorf("user %d: %v", userID, err)
		}
	}
	assertPermissionDenied(t, create(scopeViewerA), "viewer CreateMilestone")
	assertPermissionDenied(t, create(scopeInvitee), "colleague without a role CreateMilestone")
}
