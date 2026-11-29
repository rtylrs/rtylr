package application

import (
	"context"
	"errors"
	"strconv"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/platform/logger"
)

// NotificationStore is the shared notification store the Flow inbox reads
// and writes. Flow decides who should hear about a task; the store keeps the
// rows, skips the actor and former members, and pushes the live update.
type NotificationStore interface {
	// Notify reports whether a row was stored; false means the recipient
	// turned the event off, muted the task, or left the business.
	Notify(ctx context.Context, input domain.CreateNotificationInput, event domain.NotificationEvent) (bool, error)
	Resolve(ctx context.Context, resolution domain.NotificationResolution) error
	List(ctx context.Context, businessID, userID, limit, offset int64) ([]domain.Notification, int64, error)
	MarkRead(ctx context.Context, businessID, userID, id int64) error
	MarkAllRead(ctx context.Context, businessID, userID int64) error
}

var errNotificationStoreMissing = errors.New("flow notifications: store not configured")

func (s *Service) SetNotificationStore(store NotificationStore) {
	if store != nil {
		s.notifications = store
	}
}

// notificationEventTypes names each Flow inbox type in the shared event
// catalogue, which is what preferences and digests key on.
var notificationEventTypes = map[string]string{
	assignedNotification:   "flow.task.assigned",
	mentionNotification:    "flow.task.mentioned",
	commentNotification:    "flow.task.commented",
	statusNotification:     "flow.task.status_changed",
	dueSoonNotification:    "flow.task.due_soon",
	keywordNotification:    "flow.task.keyword",
	reassignedNotification: "flow.task.reassigned",
	dueChangedNotification: "flow.task.due_changed",
}

const dueSoonNotification = "due_soon"

// needsActionTypes ask the reader to act: take the task, answer the mention,
// finish before the date. They stay under "Needs you" until that happens.
var needsActionTypes = map[string]bool{
	assignedNotification: true,
	mentionNotification:  true,
	dueSoonNotification:  true,
}

func (s *Service) CreateNotification(ctx context.Context, input domain.CreateNotificationInput) error {
	_, err := s.createNotification(ctx, input)
	return err
}

// createNotification stores the row unless the recipient turned this event
// off or muted the task, which the shared store decides from their settings.
func (s *Service) createNotification(ctx context.Context, input domain.CreateNotificationInput) (bool, error) {
	if s.notifications == nil {
		return false, errNotificationStoreMissing
	}
	eventType, ok := notificationEventTypes[input.Type]
	if !ok {
		return false, errors.New("flow notifications: unknown notification type " + strconv.Quote(input.Type))
	}
	if input.EventType != "" {
		eventType = input.EventType
	}
	// A path rather than a full URL, so it opens in whichever Portal the
	// reader is using; senders that leave the app add the origin.
	link := ""
	if input.TaskID != nil && *input.TaskID > 0 {
		link = "/flow/task/" + strconv.FormatInt(*input.TaskID, 10)
	}
	return s.notifications.Notify(ctx, input, domain.NotificationEvent{
		EventType:   eventType,
		Link:        link,
		NeedsAction: needsActionTypes[input.Type],
	})
}

// resolveTaskNotifications marks open needs-action rows about a task done
// once the work they asked for happened. kind is a Flow inbox type, or empty
// for every type. A failure only leaves a row open, so it is logged.
func (s *Service) resolveTaskNotifications(ctx context.Context, businessID, taskID, userID int64, kind string) {
	if s.notifications == nil || businessID <= 0 || taskID <= 0 {
		return
	}
	eventType := ""
	if kind != "" {
		eventType = notificationEventTypes[kind]
	}
	if err := s.notifications.Resolve(ctx, domain.NotificationResolution{
		BusinessID: businessID, TaskID: taskID, UserID: userID, EventType: eventType,
	}); err != nil {
		logger.Ctx(ctx).Error("resolveTaskNotifications: failed to resolve notifications",
			logger.Int("task_id", int(taskID)), logger.String("type", kind), logger.Error(err))
	}
}

func (s *Service) ListNotifications(ctx context.Context, businessID, userID, limit, offset int64) ([]domain.Notification, int64, error) {
	if s.notifications == nil {
		return nil, 0, errNotificationStoreMissing
	}
	notifs, total, err := s.notifications.List(ctx, businessID, userID, limit, offset)
	if err != nil {
		return nil, 0, err
	}
	if err := s.repo.FillNotificationActors(ctx, businessID, notifs); err != nil {
		return nil, 0, err
	}
	return notifs, total, nil
}

func (s *Service) MarkNotificationRead(ctx context.Context, businessID, id, userID int64) error {
	if s.notifications == nil {
		return errNotificationStoreMissing
	}
	return s.notifications.MarkRead(ctx, businessID, userID, id)
}

func (s *Service) MarkAllNotificationsRead(ctx context.Context, businessID, userID int64) error {
	if s.notifications == nil {
		return errNotificationStoreMissing
	}
	return s.notifications.MarkAllRead(ctx, businessID, userID)
}
