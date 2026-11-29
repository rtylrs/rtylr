package workspaces

import (
	"context"
	"time"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
)

// TaskNotification is one Flow inbox notification for one recipient.
type TaskNotification struct {
	BusinessID   int64
	RecipientID  int64
	ActorID      int64
	TaskID       int64
	Type         string
	EventType    string
	Title        string
	Description  string
	TaskTitle    string
	Project      string
	ProjectColor string
	Link         string
	// NeedsAction keeps the row under "Needs you" until the work is done.
	NeedsAction bool
}

// TaskResolution settles the open needs-action rows about one task. UserID 0
// means every recipient; an empty EventType means every event type.
type TaskResolution struct {
	BusinessID int64
	TaskID     int64
	UserID     int64
	EventType  string
}

// StoredTaskNotification is a Flow inbox row as the shared store returns it.
type StoredTaskNotification struct {
	ID           int64
	ActorID      int64
	TaskID       int64
	Type         string
	Title        string
	Description  string
	TaskTitle    string
	Project      string
	ProjectColor string
	IsRead       bool
	CreatedAt    time.Time
}

// NotificationStore is the shared notification store behind the Flow inbox.
type NotificationStore interface {
	// NotifyTask reports whether a row was stored.
	NotifyTask(ctx context.Context, notification TaskNotification) (bool, error)
	ResolveTaskNotifications(ctx context.Context, resolution TaskResolution) error
	ListTaskNotifications(ctx context.Context, businessID, userID int64, limit, offset int32) ([]StoredTaskNotification, int64, error)
	MarkTaskNotificationRead(ctx context.Context, businessID, userID, id int64) error
	MarkAllTaskNotificationsRead(ctx context.Context, businessID, userID int64) error
}

func (m *Module) SetNotificationStore(store NotificationStore) {
	if store != nil {
		m.service.SetNotificationStore(notificationStoreAdapter{store: store})
	}
}

type notificationStoreAdapter struct{ store NotificationStore }

func (a notificationStoreAdapter) Notify(ctx context.Context, input domain.CreateNotificationInput, event domain.NotificationEvent) (bool, error) {
	n := TaskNotification{
		BusinessID:   input.BusinessID,
		RecipientID:  input.UserID,
		Type:         input.Type,
		EventType:    event.EventType,
		Title:        input.Title,
		Description:  input.Description,
		TaskTitle:    input.TaskTitle,
		Project:      input.Project,
		ProjectColor: input.ProjectColor,
		Link:         event.Link,
		NeedsAction:  event.NeedsAction,
	}
	if input.ActorID != nil {
		n.ActorID = *input.ActorID
	}
	if input.TaskID != nil {
		n.TaskID = *input.TaskID
	}
	return a.store.NotifyTask(ctx, n)
}

func (a notificationStoreAdapter) List(ctx context.Context, businessID, userID, limit, offset int64) ([]domain.Notification, int64, error) {
	rows, total, err := a.store.ListTaskNotifications(ctx, businessID, userID, int32(limit), int32(offset)) // #nosec G115 -- limit and offset come from resolvePagination, which caps them.
	if err != nil {
		return nil, 0, err
	}
	out := make([]domain.Notification, 0, len(rows))
	for _, row := range rows {
		n := domain.Notification{
			ID:           row.ID,
			UserID:       userID,
			Type:         row.Type,
			Title:        row.Title,
			Description:  row.Description,
			TaskTitle:    row.TaskTitle,
			Project:      row.Project,
			ProjectColor: row.ProjectColor,
			IsRead:       row.IsRead,
			CreatedAt:    row.CreatedAt,
		}
		if row.TaskID > 0 {
			taskID := row.TaskID
			n.TaskID = &taskID
		}
		if row.ActorID > 0 {
			actorID := row.ActorID
			n.ActorID = &actorID
		}
		out = append(out, n)
	}
	return out, total, nil
}

func (a notificationStoreAdapter) Resolve(ctx context.Context, res domain.NotificationResolution) error {
	return a.store.ResolveTaskNotifications(ctx, TaskResolution{
		BusinessID: res.BusinessID, TaskID: res.TaskID, UserID: res.UserID, EventType: res.EventType,
	})
}

func (a notificationStoreAdapter) MarkRead(ctx context.Context, businessID, userID, id int64) error {
	return a.store.MarkTaskNotificationRead(ctx, businessID, userID, id)
}

func (a notificationStoreAdapter) MarkAllRead(ctx context.Context, businessID, userID int64) error {
	return a.store.MarkAllTaskNotificationsRead(ctx, businessID, userID)
}

// Targeting is who hears about a task beyond its assignee: followers,
// per-project levels, keywords and groups.
type Targeting interface {
	FollowTask(ctx context.Context, businessID, userID, taskID int64, reason string) error
	SetFollowingTask(ctx context.Context, businessID, userID, taskID int64, following bool) error
	TaskFollows(ctx context.Context, businessID, taskID int64) (map[int64]bool, error)
	ProjectLevels(ctx context.Context, businessID, projectID int64) (map[int64]string, error)
	KeywordWatchers(ctx context.Context, businessID int64) (map[int64][]string, error)
	GroupMembers(ctx context.Context, businessID int64) (map[string][]int64, error)
}

// SetTargeting turns on following, project levels, keywords and group mentions.
func (m *Module) SetTargeting(t Targeting) {
	if t != nil {
		m.service.SetTargeting(t)
	}
}
