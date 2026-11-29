package application

import (
	"context"
	"errors"
	"strconv"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/platform/config"
)

// NotificationStore is the shared notification store the Flow inbox reads
// and writes. Flow decides who should hear about a task; the store keeps the
// rows, skips the actor and former members, and pushes the live update.
type NotificationStore interface {
	Notify(ctx context.Context, input domain.CreateNotificationInput, eventType, link string) error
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
	assignedNotification: "flow.task.assigned",
	mentionNotification:  "flow.task.mentioned",
	commentNotification:  "flow.task.commented",
	statusNotification:   "flow.task.status_changed",
	dueSoonNotification:  "flow.task.due_soon",
}

const dueSoonNotification = "due_soon"

func (s *Service) CreateNotification(ctx context.Context, input domain.CreateNotificationInput) error {
	if s.notifications == nil {
		return errNotificationStoreMissing
	}
	eventType, ok := notificationEventTypes[input.Type]
	if !ok {
		return errors.New("flow notifications: unknown notification type " + strconv.Quote(input.Type))
	}
	link := ""
	if input.TaskID != nil && *input.TaskID > 0 {
		link = config.FlowAppURL + "/task/" + strconv.FormatInt(*input.TaskID, 10)
	}
	return s.notifications.Notify(ctx, input, eventType, link)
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
