package testsupport

import (
	"context"
	"database/sql"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/modules/notifications"
	"github.com/voxire/onion/internal/modules/organization/scopes"
)

// NotificationStore backs Flow's inbox with the real shared notification
// store, so integration tests exercise the same rows production writes.
type NotificationStore struct{ module *notifications.Module }

func NewNotificationStore(db *sql.DB) NotificationStore {
	return NotificationStore{module: notifications.NewModule(context.Background(), db).WithMembers(scopes.NewReader(db))}
}

func (s NotificationStore) Notify(ctx context.Context, input domain.CreateNotificationInput, meta domain.NotificationEvent) (bool, error) {
	event := notifications.Event{
		BusinessID:   input.BusinessID,
		App:          "flow",
		EventType:    meta.EventType,
		NeedsAction:  meta.NeedsAction,
		Type:         input.Type,
		SubjectTitle: input.TaskTitle,
		ContextLabel: input.Project,
		ContextColor: input.ProjectColor,
		Title:        input.Title,
		Body:         input.Description,
		Link:         meta.Link,
		Recipients:   []int64{input.UserID},
	}
	if input.ActorID != nil {
		event.ActorID = *input.ActorID
	}
	if input.TaskID != nil {
		event.SubjectType = "task"
		event.SubjectID = *input.TaskID
	}
	created, err := s.module.Notify(ctx, event)
	return created > 0, err
}

// SetInApp switches one event on or off in the app for one person, as the
// notification settings page does.
func (s NotificationStore) SetInApp(ctx context.Context, businessID, userID int64, eventType string, enabled bool) error {
	return s.module.SavePreferences(ctx, businessID, userID, []notifications.Preference{
		{EventType: eventType, Channel: notifications.ChannelInApp, Enabled: enabled},
	})
}

func (s NotificationStore) List(ctx context.Context, businessID, userID, limit, offset int64) ([]domain.Notification, int64, error) {
	rows, total, err := s.module.ListApp(ctx, businessID, userID, "flow", int32(limit), int32(offset)) // #nosec G115 -- test limits are small constants.
	if err != nil {
		return nil, 0, err
	}
	out := make([]domain.Notification, 0, len(rows))
	for _, row := range rows {
		n := domain.Notification{
			ID: row.ID, UserID: userID, Type: row.Type, Title: row.Title, Description: row.Body,
			TaskTitle: row.SubjectTitle, Project: row.ContextLabel, ProjectColor: row.ContextColor,
			IsRead: row.IsRead, CreatedAt: row.CreatedAt,
		}
		if row.SubjectType == "task" {
			taskID := row.SubjectID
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

func (s NotificationStore) Resolve(ctx context.Context, res domain.NotificationResolution) error {
	return s.module.ResolveSubject(ctx, notifications.Resolution{
		BusinessID: res.BusinessID, App: "flow", SubjectType: "task", SubjectID: res.TaskID,
		UserID: res.UserID, EventType: res.EventType,
	})
}

func (s NotificationStore) MarkRead(ctx context.Context, businessID, userID, id int64) error {
	return s.module.MarkRead(ctx, businessID, userID, id)
}

func (s NotificationStore) MarkAllRead(ctx context.Context, businessID, userID int64) error {
	return s.module.MarkAllAppRead(ctx, businessID, userID, "flow")
}
