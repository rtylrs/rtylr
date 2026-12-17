package workspaces

import (
	"context"
	"errors"
	"fmt"
	"net/http"
	"strings"
	"unicode"
	"unicode/utf8"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/platform/tenant"
)

// maxDescribedText is how many characters of a title or a name a prompt shows.
const maxDescribedText = 80

// invalidTask is an answer the person who allowed the action gets to read.
func invalidTask(message string) error {
	return onekiterrors.New(http.StatusBadRequest, message)
}

// taskProjectID reads the project a task is meant for; 0 is none. A number
// under "project" counts as one. A name does not, and dropping it would file
// the task in My tasks.
func taskProjectID(input map[string]any) (int64, error) {
	errNotANumber := invalidTask("Give the project by its number. The number is in the project's address")
	id, err := int64Value(input["project_id"])
	if err != nil || id < 0 {
		return 0, errNotANumber
	}
	var other int64
	named := false
	if text, isText := input["project"].(string); isText {
		named = !blankOrZero(text)
	} else if other, err = int64Value(input["project"]); err != nil || other < 0 {
		return 0, errNotANumber
	}
	if name := input["project_name"]; name != nil && name != float64(0) {
		text, isText := name.(string)
		named = named || !isText || !blankOrZero(text)
	}
	switch {
	case id != 0 && other != 0 && id != other:
		return 0, invalidTask("The task names two different projects. Give one project number")
	case id != 0:
		return id, nil
	case named:
		return 0, errNotANumber
	}
	return other, nil
}

func blankOrZero(text string) bool {
	text = strings.TrimSpace(text)
	return text == "" || text == "0"
}

// newTask is a task the assistant was asked to create, read and checked. Both
// the prompt and the run come from it, so a person sees what will run.
type newTask struct {
	input domain.TaskInput
	// project and assignee are names. An empty project is My tasks.
	project  string
	assignee string
}

func (m *Module) readNewTask(ctx context.Context, input map[string]any) (newTask, error) {
	authUser, ok := authPkg.GetAuthUser(ctx)
	if !ok || authUser == nil || authUser.UserID <= 0 {
		return newTask{}, errors.New("authentication is required")
	}
	businessID, bizErr := tenant.ResolveBusinessID(ctx, authUser.BusinessID, authUser.UserID)
	if bizErr != nil {
		return newTask{}, errors.New("business scope could not be resolved")
	}

	title := strings.TrimSpace(stringValue(input["title"]))
	if title == "" {
		return newTask{}, invalidTask("The task needs a title")
	}
	if utf8.RuneCountInString(title) > 500 {
		return newTask{}, invalidTask("The title can be at most 500 characters")
	}

	priority := normalizeToolPriority(input["priority"])
	if priority == "" {
		return newTask{}, invalidTask("The priority must be none, low, medium, high or urgent")
	}

	projectID, err := taskProjectID(input)
	if err != nil {
		return newTask{}, err
	}
	var project string
	if projectID != 0 {
		p, roleErr := m.service.ProjectForRole(ctx, projectID, authUser.UserID, businessID, domain.FlowRoleMember)
		if roleErr != nil {
			return newTask{}, onekiterrors.New(http.StatusForbidden, "You can't add tasks to that project, or it doesn't exist")
		}
		if p.IsPersonal && p.OwnerID == authUser.UserID {
			projectID = 0
		} else {
			project = p.Name
		}
	}

	parentTaskID, err := optionalInt64(input["parent_task_id"])
	if err != nil {
		return newTask{}, invalidTask("Give the parent task by its number")
	}
	assigneeID, err := optionalAssigneeID(firstToolValue(input, "assignee_id", "assignee"), authUser.UserID)
	if err != nil {
		return newTask{}, invalidTask("Give the assignee by their user number, or say me")
	}
	if assigneeID == nil && projectID == 0 {
		// My tasks lists what is assigned to the person, so a task left
		// unassigned there would never show.
		assigneeID = &authUser.UserID
	}
	var assignee string
	if assigneeID != nil && *assigneeID != authUser.UserID {
		if permErr := requireFlowToolPermission(ctx, assignTaskToolPermission); permErr != nil {
			return newTask{}, permErr
		}
		if assignee, err = m.service.ColleagueName(ctx, *assigneeID, businessID); err != nil {
			logger.Ctx(ctx).Warn("assistant task assignee was not found", logger.Error(err))
			return newTask{}, invalidTask("That assignee was not found in this business")
		}
	}
	dueDate, err := optionalToolDate(input["due_date"])
	if err != nil {
		return newTask{}, invalidTask("The due date must look like 2026-12-31")
	}
	startDate, err := optionalToolDate(input["start_date"])
	if err != nil {
		return newTask{}, invalidTask("The start date must look like 2026-12-31")
	}
	estimatedHours, err := optionalFloat64(input["estimated_hours"])
	if err != nil {
		return newTask{}, invalidTask("The estimated hours must be a number")
	}
	labels, err := optionalInt64Slice(input["labels"])
	if err != nil {
		return newTask{}, invalidTask("Give the labels by their numbers")
	}
	if labelErr := m.service.RequireLabelsInBusiness(ctx, businessID, labels); labelErr != nil {
		return newTask{}, invalidTask("One or more labels were not found")
	}

	return newTask{
		project:  project,
		assignee: assignee,
		input: domain.TaskInput{
			ProjectID:      projectID,
			OwnerID:        authUser.UserID,
			BusinessID:     businessID,
			ParentTaskID:   parentTaskID,
			Title:          title,
			Description:    strings.TrimSpace(stringValue(input["description"])),
			Priority:       priority,
			AssigneeID:     assigneeID,
			ReporterID:     authUser.UserID,
			DueDate:        dueDate,
			StartDate:      startDate,
			EstimatedHours: estimatedHours,
			Labels:         labels,
		},
	}, nil
}

// DescribeCaretTool says what a write will do, for the person who allows it.
func (m *Module) DescribeCaretTool(ctx context.Context, name string, input map[string]any) (string, bool, error) {
	if name != createTaskToolName {
		return "", false, nil
	}
	if err := requireFlowToolPermission(ctx, flowToolPermissions[name]); err != nil {
		return "", true, err
	}
	task, err := m.readNewTask(ctx, input)
	if err != nil {
		return "", true, err
	}
	return task.describe(), true, nil
}

func (t newTask) describe() string {
	in := t.input
	where := "in My tasks"
	if in.ProjectID != 0 {
		where = "in the project " + describedText(t.project)
	}
	parts := []string{fmt.Sprintf("create the task %s %s", describedText(in.Title), where)}
	switch {
	case in.AssigneeID == nil:
		parts = append(parts, "unassigned")
	case *in.AssigneeID == in.OwnerID:
		parts = append(parts, "assigned to you")
	case t.assignee != "":
		parts = append(parts, "assigned to "+describedText(t.assignee))
	default:
		parts = append(parts, fmt.Sprintf("assigned to user %d", *in.AssigneeID))
	}
	if in.DueDate != nil {
		parts = append(parts, "due "+in.DueDate.Format("2006-01-02"))
	}
	if in.Priority != "none" {
		parts = append(parts, in.Priority+" priority")
	}
	if in.StartDate != nil {
		parts = append(parts, "starting "+in.StartDate.Format("2006-01-02"))
	}
	if in.EstimatedHours != nil {
		parts = append(parts, fmt.Sprintf("estimated at %g hours", *in.EstimatedHours))
	}
	if in.ParentTaskID != nil {
		parts = append(parts, fmt.Sprintf("under task %d", *in.ParentTaskID))
	}
	if len(in.Labels) > 0 {
		parts = append(parts, fmt.Sprintf("with %d labels", len(in.Labels)))
	}
	if in.Description != "" {
		parts = append(parts, "with the description "+describedText(in.Description))
	}
	return strings.Join(parts, ", ")
}

// describedText quotes text on one line and cuts it when it is long. Marks that
// change the reading direction are dropped, so they cannot reorder the prompt.
func describedText(text string) string {
	text = strings.Map(func(r rune) rune {
		switch {
		case unicode.IsSpace(r), unicode.IsControl(r):
			return ' '
		case unicode.Is(unicode.Bidi_Control, r):
			return -1
		}
		return r
	}, text)
	text = strings.Join(strings.Fields(text), " ")
	if runes := []rune(text); len(runes) > maxDescribedText {
		text = strings.TrimSpace(string(runes[:maxDescribedText])) + "..."
	}
	return `"` + text + `"`
}

func (m *Module) executeCreateTaskTool(ctx context.Context, input map[string]any) (map[string]any, error) {
	asked, err := m.readNewTask(ctx, input)
	if err != nil {
		return nil, err
	}
	task, err := m.service.CreateTask(ctx, asked.input)
	if err != nil {
		return nil, err
	}

	return map[string]any{
		"task": map[string]any{
			"id":              task.ID,
			"title":           task.Title,
			"description":     task.Description,
			"status":          task.Status,
			"priority":        task.Priority,
			"project_id":      task.ProjectID,
			"workspace_id":    task.WorkspaceID,
			"parent_task_id":  task.ParentTaskID,
			"assignee_id":     task.AssigneeID,
			"reporter_id":     task.ReporterID,
			"due_date":        formatToolDate(task.DueDate),
			"start_date":      formatToolDate(task.StartDate),
			"estimated_hours": task.EstimatedHours,
			"labels":          task.Labels,
		},
	}, nil
}
