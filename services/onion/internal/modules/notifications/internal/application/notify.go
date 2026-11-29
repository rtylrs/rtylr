package application

import (
	"context"
	"errors"
	"fmt"

	"github.com/voxire/onion/internal/modules/notifications/internal/domain"
	"github.com/voxire/onion/internal/platform/wsbus"
)

type eventStore interface {
	CreateEvent(ctx context.Context, notification domain.Notification) (bool, error)
	ListApp(ctx context.Context, businessID, userID int64, app string, limit, offset int32) ([]domain.Notification, int64, error)
	MarkAllAppRead(ctx context.Context, businessID, userID int64, app string) error
}

// MemberDirectory answers who owns a business and who is still active in it.
type MemberDirectory interface {
	ActiveBusinessOwner(ctx context.Context, businessID int64) (int64, error)
	IsBusinessUser(ctx context.Context, businessID, userID int64) (bool, error)
}

var ErrNotConfigured = errors.New("notifications: event store or member directory not configured")

func (s *Service) SetMemberDirectory(members MemberDirectory) { s.members = members }

// Notify stores one in-app notification per eligible recipient and tells each
// recipient's open sessions to refresh. It returns how many new rows are
// shown in the app.
// The actor, anyone no longer active in the business, anyone who muted the
// record, and anyone who turned this event off on every channel are skipped;
// a recipient who already has this dedupe key is skipped without error. A row
// wanted by email but not in the app is stored hidden, for the email alone.
func (s *Service) Notify(ctx context.Context, event domain.Event) (int, error) {
	if s.events == nil || s.members == nil {
		return 0, ErrNotConfigured
	}
	if event.BusinessID <= 0 || event.App == "" || event.EventType == "" || event.Title == "" {
		return 0, fmt.Errorf("notifications: business, app, event type and title are required")
	}
	ownerID, err := s.members.ActiveBusinessOwner(ctx, event.BusinessID)
	if err != nil {
		return 0, fmt.Errorf("notifications: resolve business owner: %w", err)
	}
	kind := event.Type
	if kind == "" {
		kind = "info"
	}

	created := 0
	seen := make(map[int64]struct{}, len(event.Recipients))
	for _, recipient := range event.Recipients {
		if recipient <= 0 || recipient == event.ActorID {
			continue
		}
		if _, dup := seen[recipient]; dup {
			continue
		}
		seen[recipient] = struct{}{}

		member, err := s.members.IsBusinessUser(ctx, event.BusinessID, recipient)
		if err != nil {
			return created, fmt.Errorf("notifications: check membership: %w", err)
		}
		if !member {
			continue
		}
		route, err := s.route(ctx, event, recipient)
		if err != nil {
			return created, fmt.Errorf("notifications: check preferences: %w", err)
		}
		if !route.inApp && !route.email && !route.push {
			continue
		}

		inserted, err := s.events.CreateEvent(ctx, domain.Notification{
			OwnerID:      ownerID,
			BusinessID:   event.BusinessID,
			UserID:       recipient,
			App:          event.App,
			EventType:    event.EventType,
			Title:        event.Title,
			Body:         event.Body,
			Type:         kind,
			ActorID:      event.ActorID,
			SubjectType:  event.SubjectType,
			SubjectID:    event.SubjectID,
			SubjectTitle: event.SubjectTitle,
			ContextLabel: event.ContextLabel,
			ContextColor: event.ContextColor,
			DedupeKey:    event.DedupeKey,
			NeedsAction:  event.NeedsAction,
			Link:         event.Link,
			ShowInApp:    route.inApp,
			EmailWanted:  route.email,
			EmailDueAt:   route.emailDue,
			PushWanted:   route.push,
			PushDueAt:    route.pushDue,
			Breakthrough: route.breakthrough,
		})
		if err != nil {
			return created, fmt.Errorf("notifications: store notification: %w", err)
		}
		if !inserted {
			continue
		}
		// Only rows shown in the app count: an email-only row did not put
		// anything in front of the person yet, so the app may fall back.
		if !route.inApp {
			continue
		}
		created++
		invalidateNotificationsScope(ctx, event.BusinessID, recipient)
		wsbus.Publish(wsbus.Event{
			Topic:    fmt.Sprintf("user:%d", recipient),
			Type:     "notification.created",
			EntityID: recipient,
		})
	}
	return created, nil
}

// ListApp is one app's slice of the recipient's notifications, newest first.
func (s *Service) ListApp(ctx context.Context, businessID, userID int64, app string, limit, offset int32) ([]domain.Notification, int64, error) {
	if s.events == nil {
		return nil, 0, ErrNotConfigured
	}
	return s.events.ListApp(ctx, businessID, userID, app, limit, offset)
}

func (s *Service) MarkAllAppRead(ctx context.Context, businessID, userID int64, app string) error {
	if s.events == nil {
		return ErrNotConfigured
	}
	if err := s.events.MarkAllAppRead(ctx, businessID, userID, app); err != nil {
		return err
	}
	invalidateNotificationsScope(ctx, businessID, userID)
	return nil
}
