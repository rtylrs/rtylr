package api

import (
	"context"
	"testing"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/testsupport"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/application"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/testutil"
	flowcyclev2 "github.com/voxire/voxie/gen/go/flow/cycle/v2"
	flowprojectv1 "github.com/voxire/voxie/gen/go/flow/project/v1"
	flowtaskv1 "github.com/voxire/voxie/gen/go/flow/task/v1"
	flowtaskv2 "github.com/voxire/voxie/gen/go/flow/task/v2"
	flowworkspacev1 "github.com/voxire/voxie/gen/go/flow/workspace/v1"
)

func TestDirectAuthorizationMatrix(t *testing.T) {
	assignedUserID := int64(8)
	testutil.RunDirectAuthorizationCases(t, []testutil.DirectAuthorizationCase{
		{Name: "flow projects view", App: authorization.AppFlow, Permission: "flow:projects:view", Call: func(ctx context.Context) (any, error) {
			response, err := NewProjectAPI(application.NewService(ctx, testsupport.NewRepository(testutil.DirectAuthorizationDB(ctx)))).ListProjects(ctx, nil)
			return response, err
		}},
		{Name: "flow projects create", App: authorization.AppFlow, Permission: "flow:projects:create", Call: func(ctx context.Context) (any, error) {
			response, err := NewProjectAPI(application.NewService(ctx, testsupport.NewRepository(testutil.DirectAuthorizationDB(ctx)))).CreateProject(ctx, nil)
			return response, err
		}},
		// Project 7301 and tasks 7302 and 7303 are the Flow rows in
		// 70_direct_authorization.sql. An id with no row is refused, so a
		// missing fixture looks exactly like a denied permission.
		{Name: "flow projects edit", App: authorization.AppFlow, Permission: "flow:projects:edit", Call: func(ctx context.Context) (any, error) {
			response, err := NewProjectAPI(application.NewService(ctx, testsupport.NewRepository(testutil.DirectAuthorizationDB(ctx)))).UpdateProject(ctx, &flowprojectv1.UpdateProjectRequest{Id: 7301})
			return response, err
		}},
		{Name: "flow projects assign", App: authorization.AppFlow, Permission: "flow:projects:assign", Call: func(ctx context.Context) (any, error) {
			response, err := NewProjectAPI(application.NewService(ctx, testsupport.NewRepository(testutil.DirectAuthorizationDB(ctx)))).AddProjectMember(ctx, &flowprojectv1.AddProjectMemberRequest{ProjectId: testutil.Int64Ptr(7301), UserId: testutil.Int64Ptr(assignedUserID)})
			return response, err
		}},
		{Name: "flow tasks view", App: authorization.AppFlow, Permission: "flow:tasks:view", Call: func(ctx context.Context) (any, error) {
			response, err := NewTaskAPI(application.NewService(ctx, testsupport.NewRepository(testutil.DirectAuthorizationDB(ctx)))).ListTasks(ctx, &flowtaskv1.ListTasksRequest{})
			return response, err
		}},
		{Name: "flow tasks create", App: authorization.AppFlow, Permission: "flow:tasks:create", Call: func(ctx context.Context) (any, error) {
			response, err := NewTaskAPI(application.NewService(ctx, testsupport.NewRepository(testutil.DirectAuthorizationDB(ctx)))).CreateTask(ctx, &flowtaskv1.CreateTaskRequest{})
			return response, err
		}},
		{Name: "flow tasks edit", App: authorization.AppFlow, Permission: "flow:tasks:edit", Call: func(ctx context.Context) (any, error) {
			response, err := NewTaskAPI(application.NewService(ctx, testsupport.NewRepository(testutil.DirectAuthorizationDB(ctx)))).UpdateTask(ctx, &flowtaskv1.UpdateTaskRequest{Id: 7302, Body: &flowtaskv1.UpdateTaskBody{Title: "Direct Authorization Task"}})
			return response, err
		}},
		{Name: "flow tasks edit field values", App: authorization.AppFlow, Permission: "flow:tasks:edit", Call: func(ctx context.Context) (any, error) {
			response, err := NewTaskAPIV2(application.NewService(ctx, testsupport.NewRepository(testutil.DirectAuthorizationDB(ctx)))).SetTaskFieldValues(ctx, &flowtaskv2.SetTaskFieldValuesRequest{TaskId: testutil.Int64Ptr(7302), Values: []*flowtaskv2.TaskFieldValueInput{}})
			return response, err
		}},
		{Name: "flow tasks assign", App: authorization.AppFlow, Permission: "flow:tasks:assign", Extra: []string{"flow:tasks:create"}, Call: func(ctx context.Context) (any, error) {
			response, err := NewTaskAPI(application.NewService(ctx, testsupport.NewRepository(testutil.DirectAuthorizationDB(ctx)))).CreateTask(ctx, &flowtaskv1.CreateTaskRequest{AssigneeId: &assignedUserID})
			return response, err
		}},
		// Task relations. Fixture tasks 7302 and 7303 share a project with
		// relation 7304 between them (70_direct_authorization.sql).
		{Name: "flow task relations view", App: authorization.AppFlow, Permission: "flow:tasks:view", Call: func(ctx context.Context) (any, error) {
			response, err := NewTaskAPIV2(application.NewService(ctx, testsupport.NewRepository(testutil.DirectAuthorizationDB(ctx)))).ListTaskRelations(ctx, &flowtaskv2.ListTaskRelationsRequest{TaskId: 7303})
			return response, err
		}},
		{Name: "flow task relations add", App: authorization.AppFlow, Permission: "flow:tasks:edit", Call: func(ctx context.Context) (any, error) {
			response, err := NewTaskAPIV2(application.NewService(ctx, testsupport.NewRepository(testutil.DirectAuthorizationDB(ctx)))).AddTaskRelation(ctx, &flowtaskv2.AddTaskRelationRequest{TaskId: 7302, Body: &flowtaskv2.AddTaskRelationBody{OtherTaskId: 7303, Type: "relates"}})
			return response, err
		}},
		{Name: "flow task relations remove", App: authorization.AppFlow, Permission: "flow:tasks:edit", Call: func(ctx context.Context) (any, error) {
			response, err := NewTaskAPIV2(application.NewService(ctx, testsupport.NewRepository(testutil.DirectAuthorizationDB(ctx)))).RemoveTaskRelation(ctx, &flowtaskv2.RemoveTaskRelationRequest{TaskId: 7303, RelationId: 7304})
			return response, err
		}},
		{Name: "flow tasks set parent", App: authorization.AppFlow, Permission: "flow:tasks:edit", Call: func(ctx context.Context) (any, error) {
			response, err := NewTaskAPIV2(application.NewService(ctx, testsupport.NewRepository(testutil.DirectAuthorizationDB(ctx)))).SetTaskParent(ctx, &flowtaskv2.SetTaskParentRequest{Id: 7302, Body: &flowtaskv2.SetTaskParentBody{}})
			return response, err
		}},
		{Name: "flow epic rollups view", App: authorization.AppFlow, Permission: "flow:tasks:view", Call: func(ctx context.Context) (any, error) {
			response, err := NewTaskAPIV2(application.NewService(ctx, testsupport.NewRepository(testutil.DirectAuthorizationDB(ctx)))).ListEpicRollups(ctx, &flowtaskv2.ListEpicRollupsRequest{ProjectId: testutil.Int64Ptr(7301)})
			return response, err
		}},
		{Name: "flow cycle task move", App: authorization.AppFlow, Permission: "flow:tasks:edit", Call: func(ctx context.Context) (any, error) {
			taskID := int64(7302)
			response, err := NewCycleAPIV2(application.NewService(ctx, testsupport.NewRepository(testutil.DirectAuthorizationDB(ctx)))).MoveCycleTask(ctx, &flowcyclev2.MoveCycleTaskRequest{TaskId: &taskID})
			return response, err
		}},
		{Name: "flow team manage", App: authorization.AppFlow, Permission: "flow:team:manage", Call: func(ctx context.Context) (any, error) {
			response, err := NewWorkspaceAPI(application.NewService(ctx, testsupport.NewRepository(testutil.DirectAuthorizationDB(ctx)))).AddWorkspaceMember(ctx, &flowworkspacev1.AddWorkspaceMemberRequest{WorkspaceId: testutil.Int64Ptr(1), UserId: testutil.Int64Ptr(assignedUserID), Role: "member"})
			return response, err
		}},
		{Name: "flow managers manage", App: authorization.AppFlow, Permission: "flow:managers:manage", Call: func(ctx context.Context) (any, error) {
			response, err := NewWorkspaceAPI(application.NewService(ctx, testsupport.NewRepository(testutil.DirectAuthorizationDB(ctx)))).UpdateWorkspaceMemberRole(ctx, &flowworkspacev1.UpdateWorkspaceMemberRoleRequest{WorkspaceId: testutil.Int64Ptr(1), UserId: testutil.Int64Ptr(assignedUserID), Role: "admin"})
			return response, err
		}},
	})
}
