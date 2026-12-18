package workspaces

import (
	"context"
	"errors"
	"fmt"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/tenant"
)

const (
	listTasksToolName         = "flow.list_tasks"
	getTaskToolName           = "flow.get_task"
	createTaskToolName        = "flow.create_task"
	defaultListTasksToolLimit = int64(20)
	maxListTasksToolLimit     = int64(50)
	taskToolTimestampDate     = "2006-01-02T15:04:05Z"
)

type listTasksToolInput struct {
	ProjectID  int64
	Status     string
	AssigneeID *int64
	Priority   string
	ActiveOnly bool
	Compact    bool
	Page       int64
	Limit      int64
}

func (m *Module) ExecuteCaretTool(ctx context.Context, name string, input map[string]any) (map[string]any, bool, error) {
	required, dispatched := flowToolPermissions[name]
	if !dispatched {
		return nil, false, nil
	}
	if err := requireFlowToolPermission(ctx, required); err != nil {
		return nil, true, err
	}
	switch name {
	case listTasksToolName:
		output, err := m.executeListTasksTool(ctx, input)
		return output, true, err
	case getTaskToolName:
		output, err := m.executeGetTaskTool(ctx, input)
		return output, true, err
	case createTaskToolName:
		output, err := m.executeCreateTaskTool(ctx, input)
		return output, true, err
	default:
		return nil, true, fmt.Errorf("flow tool %q has no executor", name)
	}
}

func (m *Module) executeListTasksTool(ctx context.Context, input map[string]any) (map[string]any, error) {
	authUser, ok := authPkg.GetAuthUser(ctx)
	if !ok || authUser == nil || authUser.UserID <= 0 {
		return nil, errors.New("authentication is required")
	}
	businessID, bizErr := tenant.ResolveBusinessID(ctx, authUser.BusinessID, authUser.UserID)
	if bizErr != nil {
		return nil, errors.New("business scope could not be resolved")
	}

	parsed, err := parseListTasksToolInput(input, authUser.UserID)
	if err != nil {
		return nil, err
	}

	if parsed.ProjectID != 0 && !m.service.IsProjectMember(ctx, authUser.UserID, businessID, parsed.ProjectID) {
		return nil, errors.New("permission denied")
	}

	// X2: Caret's context is the business, not a workspace. ListTasksV2 scopes
	// to the caller's business and filters row by row on what the caller can
	// actually open, which is stricter than the workspace listing this replaced.
	offset := (parsed.Page - 1) * parsed.Limit
	// An archived task keeps its open status, but My tasks does not show it.
	done := parsed.Status == domain.TaskStatusDone || parsed.Status == domain.TaskStatusCancelled
	hideArchived := parsed.ActiveOnly || (parsed.Status != "" && !done)
	tasks, total, err := m.service.ListTasksV2(ctx, authUser.UserID, businessID, domain.ListTasksFilter{
		ProjectID:    parsed.ProjectID,
		Status:       parsed.Status,
		AssigneeID:   parsed.AssigneeID,
		Priority:     parsed.Priority,
		ActiveOnly:   parsed.ActiveOnly,
		HideArchived: hideArchived,
		Compact:      parsed.Compact,
		Limit:        parsed.Limit,
		Offset:       offset,
	})
	if err != nil {
		return nil, err
	}

	payloads := make([]map[string]any, 0, len(tasks))
	for _, task := range tasks {
		payloads = append(payloads, taskToolPayload(task))
	}

	return map[string]any{
		"tasks":     payloads,
		"total":     total,
		"returned":  len(payloads),
		"page":      parsed.Page,
		"page_size": parsed.Limit,
		"has_more":  offset+int64(len(payloads)) < total,
		"filters": map[string]any{
			"project_id":  parsed.ProjectID,
			"status":      parsed.Status,
			"assignee_id": parsed.AssigneeID,
			"priority":    parsed.Priority,
			"active_only": parsed.ActiveOnly,
		},
	}, nil
}

func (m *Module) executeGetTaskTool(ctx context.Context, input map[string]any) (map[string]any, error) {
	authUser, ok := authPkg.GetAuthUser(ctx)
	if !ok || authUser == nil || authUser.UserID <= 0 {
		return nil, errors.New("authentication is required")
	}
	businessID, bizErr := tenant.ResolveBusinessID(ctx, authUser.BusinessID, authUser.UserID)
	if bizErr != nil {
		return nil, errors.New("business scope could not be resolved")
	}

	taskID, err := parseGetTaskToolInput(input)
	if err != nil {
		return nil, err
	}

	if !m.service.IsTaskMember(ctx, authUser.UserID, businessID, taskID) {
		return nil, errors.New("permission denied")
	}

	detail, err := m.service.GetTaskDetail(ctx, taskID)
	if err != nil {
		return nil, err
	}

	return taskDetailToolPayload(detail), nil
}
