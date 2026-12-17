package application

import (
	"context"
	"errors"
	"fmt"
	"strconv"
	"time"

	"github.com/voxire/onion/internal/modules/notifications/internal/domain"
	"github.com/voxire/onion/internal/platform/cache/cacher"
	cacheKeys "github.com/voxire/onion/internal/platform/cache/keys"
	"github.com/voxire/onion/internal/platform/cursor"
	"github.com/voxire/onion/internal/platform/wsbus"
)

// Notifications are per-user and hot-read; piggyback on UserPrefix so
// /invalidate-cache?type=user covers them too.
const notificationsTTL = 30 * time.Second

type repository interface {
	EraseUserData(ctx context.Context, userID int64) error
	Create(ctx context.Context, notification domain.Notification) error
	List(ctx context.Context, businessID, userID int64) ([]domain.Notification, error)
	MarkRead(ctx context.Context, businessID, userID, notificationID int64) error
	MarkAllRead(ctx context.Context, businessID, userID int64) error
}

type pagedRepository interface {
	ListPage(ctx context.Context, businessID, userID int64, filter domain.ListFilter, limit int32, cursorCreatedAt *time.Time, cursorID *int64) ([]domain.Notification, error)
	CountNeedsYou(ctx context.Context, businessID, userID int64, filter domain.ListFilter) (int64, error)
}

type resolvingRepository interface {
	Resolve(ctx context.Context, businessID, userID, notificationID int64) error
	ResolveSubject(ctx context.Context, res domain.Resolution) ([]int64, error)
}

// ActorNames returns display names for the given users in a business. Users
// it does not know are left out.
type ActorNames func(ctx context.Context, businessID int64, userIDs []int64) (map[int64]string, error)

const (
	defaultPageSize int32 = 100
	maxPageSize     int32 = 100
)

type NotificationPage struct {
	Notifications []domain.Notification
	NextCursor    string
	// NeedsYouCount is how many rows match on every page together, when the
	// filter asks for NeedsYou.
	NeedsYouCount int64
}

type Service struct {
	repo       repository
	events     eventStore
	members    MemberDirectory
	actorNames ActorNames
	// now is the clock; tests replace it.
	now func() time.Time
	// mail and recipients send the emails; both nil means no email.
	mail       Mailer
	recipients RecipientDirectory
	links      Links
	// push sends Web Push; nil means push is off on this server.
	push Pusher
	// people lists a business's people for the settings page.
	people PeopleDirectory
	// access reads what someone may do, for events addressed by permission.
	access AccessReader
}

func (s *Service) clock() time.Time {
	if s.now != nil {
		return s.now()
	}
	return time.Now()
}

// SetClock replaces the service's clock, for tests.
func (s *Service) SetClock(now func() time.Time) { s.now = now }

func (s *Service) SetActorNames(names ActorNames) { s.actorNames = names }

func NewService(_ context.Context, repo repository) *Service {
	s := &Service{repo: repo}
	if events, ok := repo.(eventStore); ok {
		s.events = events
	}
	return s
}

func notificationsKey(businessID, userID int64, filter domain.ListFilter, limit int32, cursorID *int64) string {
	cursor := ""
	if cursorID != nil {
		cursor = strconv.FormatInt(*cursorID, 10)
	}
	return cacheKeys.Scoped("notifications", businessID, fmt.Sprintf("user:%d|app:%s|kind:%s|unread:%t|done:%t|needs:%t|limit:%d|cursor:%s",
		userID, filter.App, filter.Kind, filter.Unread, filter.Done, filter.NeedsYou, limit, cursor))
}

func invalidateNotificationsScope(ctx context.Context, businessID, userID int64) {
	cacher.InvalidateScope(ctx,
		cacheKeys.UserPrefix(userID),
		cacheKeys.Scoped("notifications", businessID, fmt.Sprintf("user:%d*", userID)),
	)
}

func (s *Service) List(ctx context.Context, businessID, userID int64) ([]domain.Notification, error) {
	page, err := s.ListPage(ctx, businessID, userID, domain.ListFilter{}, 0, "")
	return page.Notifications, err
}

// ErrInvalidFilter is a list filter the server does not know.
var ErrInvalidFilter = errors.New("notifications: invalid filter")

// ListPage is one page of the recipient's notifications, newest first,
// narrowed by the filter.
func (s *Service) ListPage(ctx context.Context, businessID, userID int64, filter domain.ListFilter, limit int32, token string) (NotificationPage, error) {
	if filter.Kind != "" && !domain.FilterKinds[filter.Kind] {
		return NotificationPage{}, ErrInvalidFilter
	}
	if len(filter.App) > 32 {
		return NotificationPage{}, ErrInvalidFilter
	}
	if filter.NeedsYou && filter.Done {
		return NotificationPage{}, ErrInvalidFilter
	}
	filter.DoneSince = nil
	if filter.Done {
		since := s.clock().Add(-domain.DoneHistory).UTC()
		filter.DoneSince = &since
	}
	if limit <= 0 {
		limit = defaultPageSize
	}
	if limit > maxPageSize {
		limit = maxPageSize
	}

	var createdAt *time.Time
	var id *int64
	if token != "" {
		boundary, err := cursor.DecodeCreatedAtID(token)
		if err != nil {
			return NotificationPage{}, err
		}
		createdAt, id = &boundary.CreatedAt, &boundary.ID
	}

	return cacher.Of[NotificationPage]().GetOrComputeSingle(ctx,
		notificationsKey(businessID, userID, filter, limit, id)+"|domain=v5",
		func(ctx context.Context) (NotificationPage, error) {
			var rows []domain.Notification
			var needsYou int64
			var err error
			if repo, ok := s.repo.(pagedRepository); ok {
				rows, err = repo.ListPage(ctx, businessID, userID, filter, limit+1, createdAt, id)
				if err == nil && filter.NeedsYou {
					needsYou, err = repo.CountNeedsYou(ctx, businessID, userID, filter)
				}
			} else {
				rows, err = s.repo.List(ctx, businessID, userID)
			}
			if err != nil {
				return NotificationPage{}, err
			}
			if err := s.fillActorNames(ctx, businessID, rows); err != nil {
				return NotificationPage{}, err
			}
			page := NotificationPage{Notifications: rows, NeedsYouCount: needsYou}
			if int32(len(rows)) > limit { // #nosec G115 -- Reviewed width conversion uses validated application limits and the established database or contract field width.
				last := rows[limit-1]
				page.Notifications = rows[:limit]
				page.NextCursor = cursor.EncodeCreatedAtID(cursor.CreatedAtID{CreatedAt: last.CreatedAt, ID: last.ID})
			}
			return page, nil
		}, cacher.WithExpiry(ctx, notificationsTTL))
}

func (s *Service) MarkRead(ctx context.Context, businessID, userID, notificationID int64) error {
	if err := s.repo.MarkRead(ctx, businessID, userID, notificationID); err != nil {
		return err
	}
	invalidateNotificationsScope(ctx, businessID, userID)
	return nil
}

func (s *Service) MarkAllRead(ctx context.Context, businessID, userID int64) error {
	if err := s.repo.MarkAllRead(ctx, businessID, userID); err != nil {
		return err
	}
	invalidateNotificationsScope(ctx, businessID, userID)
	return nil
}

func (s *Service) Create(ctx context.Context, notification domain.Notification) error {
	if notification.OwnerID <= 0 || notification.BusinessID <= 0 || notification.UserID <= 0 {
		return fmt.Errorf("notification owner, business, and recipient are required")
	}
	if notification.Title == "" || notification.Type == "" {
		return fmt.Errorf("notification title and type are required")
	}
	if err := s.repo.Create(ctx, notification); err != nil {
		return err
	}
	invalidateNotificationsScope(ctx, notification.BusinessID, notification.UserID)
	return nil
}

func (s *Service) fillActorNames(ctx context.Context, businessID int64, rows []domain.Notification) error {
	if s.actorNames == nil || len(rows) == 0 {
		return nil
	}
	seen := make(map[int64]struct{})
	ids := make([]int64, 0)
	for _, n := range rows {
		if _, dup := seen[n.ActorID]; n.ActorID > 0 && !dup {
			seen[n.ActorID] = struct{}{}
			ids = append(ids, n.ActorID)
		}
	}
	if len(ids) == 0 {
		return nil
	}
	names, err := s.actorNames(ctx, businessID, ids)
	if err != nil {
		return fmt.Errorf("notifications: actor names: %w", err)
	}
	for i := range rows {
		rows[i].ActorName = names[rows[i].ActorID]
	}
	return nil
}

// Resolve is the reader pressing Done on a needs-action notification. Their
// other open tabs are told to refresh.
func (s *Service) Resolve(ctx context.Context, businessID, userID, notificationID int64) error {
	repo, ok := s.repo.(resolvingRepository)
	if !ok {
		return ErrNotConfigured
	}
	if err := repo.Resolve(ctx, businessID, userID, notificationID); err != nil {
		return err
	}
	invalidateNotificationsScope(ctx, businessID, userID)
	wsbus.Publish(wsbus.Event{
		Topic:    fmt.Sprintf("user:%d", userID),
		Type:     "notification.updated",
		EntityID: userID,
	})
	return nil
}

// ResolveSubject settles open needs-action rows after the app saw the work
// done, and tells each affected recipient's open sessions to refresh.
func (s *Service) ResolveSubject(ctx context.Context, res domain.Resolution) error {
	if res.BusinessID <= 0 || res.App == "" || res.SubjectType == "" || res.SubjectID <= 0 {
		return fmt.Errorf("notifications: business, app and subject are required to resolve")
	}
	repo, ok := s.repo.(resolvingRepository)
	if !ok {
		return ErrNotConfigured
	}
	recipients, err := repo.ResolveSubject(ctx, res)
	if err != nil {
		return err
	}
	for _, recipient := range recipients {
		invalidateNotificationsScope(ctx, res.BusinessID, recipient)
		wsbus.Publish(wsbus.Event{
			Topic:    fmt.Sprintf("user:%d", recipient),
			Type:     "notification.updated",
			EntityID: recipient,
		})
	}
	return nil
}
