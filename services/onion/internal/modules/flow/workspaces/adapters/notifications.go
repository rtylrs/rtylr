package workspaceadapters

import (
	"context"

	"github.com/voxire/onion/internal/modules/flow/workspaces"
	"github.com/voxire/onion/internal/modules/notifications"
)

const flowApp = "flow"

type flowNotificationStore struct{ module *notifications.Module }

// NewNotificationStore backs the Flow inbox with the shared notification store.
func NewNotificationStore(module *notifications.Module) workspaces.NotificationStore {
	return flowNotificationStore{module: module}
}

func (a flowNotificationStore) NotifyTask(ctx context.Context, n workspaces.TaskNotification) (bool, error) {
	event := notifications.Event{
		BusinessID:   n.BusinessID,
		App:          flowApp,
		EventType:    n.EventType,
		Type:         n.Type,
		ActorID:      n.ActorID,
		SubjectTitle: n.TaskTitle,
		ContextLabel: n.Project,
		ContextColor: n.ProjectColor,
		Title:        n.Title,
		Body:         n.Description,
		Link:         n.Link,
		NeedsAction:  n.NeedsAction,
		Recipients:   []int64{n.RecipientID},
	}
	if n.TaskID > 0 {
		event.SubjectType = "task"
		event.SubjectID = n.TaskID
	}
	created, err := a.module.Notify(ctx, event)
	return created > 0, err
}

func (a flowNotificationStore) ResolveTaskNotifications(ctx context.Context, res workspaces.TaskResolution) error {
	return a.module.ResolveSubject(ctx, notifications.Resolution{
		BusinessID:  res.BusinessID,
		App:         flowApp,
		SubjectType: "task",
		SubjectID:   res.TaskID,
		UserID:      res.UserID,
		EventType:   res.EventType,
	})
}

func (a flowNotificationStore) ListTaskNotifications(ctx context.Context, businessID, userID int64, limit, offset int32) ([]workspaces.StoredTaskNotification, int64, error) {
	rows, total, err := a.module.ListApp(ctx, businessID, userID, flowApp, limit, offset)
	if err != nil {
		return nil, 0, err
	}
	out := make([]workspaces.StoredTaskNotification, 0, len(rows))
	for _, row := range rows {
		stored := workspaces.StoredTaskNotification{
			ID:           row.ID,
			ActorID:      row.ActorID,
			Type:         row.Type,
			Title:        row.Title,
			Description:  row.Body,
			TaskTitle:    row.SubjectTitle,
			Project:      row.ContextLabel,
			ProjectColor: row.ContextColor,
			IsRead:       row.IsRead,
			CreatedAt:    row.CreatedAt,
		}
		if row.SubjectType == "task" {
			stored.TaskID = row.SubjectID
		}
		out = append(out, stored)
	}
	return out, total, nil
}

func (a flowNotificationStore) MarkTaskNotificationRead(ctx context.Context, businessID, userID, id int64) error {
	return a.module.MarkRead(ctx, businessID, userID, id)
}

func (a flowNotificationStore) MarkAllTaskNotificationsRead(ctx context.Context, businessID, userID int64) error {
	return a.module.MarkAllAppRead(ctx, businessID, userID, flowApp)
}

// GroupDirectory lists a business's groups and who is in each.
type GroupDirectory interface {
	BusinessGroupMembers(ctx context.Context, businessID int64) (map[string][]int64, error)
}

type flowTargeting struct {
	module *notifications.Module
	groups GroupDirectory
}

// NewTargeting backs following, project levels, keywords and group mentions
// with the shared notification store and the business's groups.
func NewTargeting(module *notifications.Module, groups GroupDirectory) workspaces.Targeting {
	return flowTargeting{module: module, groups: groups}
}

func taskSubject(businessID, taskID int64) notifications.Subject {
	return notifications.Subject{BusinessID: businessID, App: flowApp, SubjectType: "task", SubjectID: taskID}
}

func (t flowTargeting) FollowTask(ctx context.Context, businessID, userID, taskID int64, reason string) error {
	return t.module.FollowAuto(ctx, taskSubject(businessID, taskID), userID, reason)
}

func (t flowTargeting) SetFollowingTask(ctx context.Context, businessID, userID, taskID int64, following bool) error {
	return t.module.SetFollowing(ctx, taskSubject(businessID, taskID), userID, following)
}

func (t flowTargeting) TaskFollows(ctx context.Context, businessID, taskID int64) (map[int64]bool, error) {
	return t.module.Follows(ctx, taskSubject(businessID, taskID))
}

func (t flowTargeting) ProjectLevels(ctx context.Context, businessID, projectID int64) (map[int64]string, error) {
	return t.module.ScopeLevels(ctx, businessID, flowApp, "project", projectID)
}

func (t flowTargeting) KeywordWatchers(ctx context.Context, businessID int64) (map[int64][]string, error) {
	return t.module.KeywordWatchers(ctx, businessID)
}

func (t flowTargeting) GroupMembers(ctx context.Context, businessID int64) (map[string][]int64, error) {
	if t.groups == nil {
		return nil, nil
	}
	return t.groups.BusinessGroupMembers(ctx, businessID)
}
