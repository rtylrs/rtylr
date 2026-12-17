package infrastructure

import (
	"context"
	"database/sql"
	"fmt"
	"time"

	"github.com/voxire/onion/internal/modules/notifications/internal/domain"
	"github.com/voxire/onion/internal/modules/notifications/internal/infrastructure/persistence/sqlc"
	"github.com/voxire/onion/internal/platform/logger"
)

type Repository struct {
	db      *sql.DB
	queries *sqlc.Queries
}

func NewRepository(db *sql.DB) *Repository {
	return &Repository{
		db:      db,
		queries: sqlc.New(db),
	}
}

func (r *Repository) Create(ctx context.Context, notification domain.Notification) error {
	return r.queries.CreateNotification(ctx, sqlc.CreateNotificationParams{
		OwnerID:    notification.OwnerID,
		BusinessID: notification.BusinessID,
		UserID:     notification.UserID,
		Title:      notification.Title,
		Body:       sql.NullString{String: notification.Body, Valid: notification.Body != ""},
		Type:       notification.Type,
		Link:       sql.NullString{String: notification.Link, Valid: notification.Link != ""},
	})
}

func (r *Repository) List(ctx context.Context, businessID, userID int64) ([]domain.Notification, error) {
	return r.ListPage(ctx, businessID, userID, domain.ListFilter{}, 100, nil, nil)
}

func (r *Repository) ListPage(ctx context.Context, businessID, userID int64, filter domain.ListFilter, limit int32, cursorCreatedAt *time.Time, cursorID *int64) ([]domain.Notification, error) {
	pattern, also := kindPatterns(filter.Kind)
	params := sqlc.ListNotificationsParams{
		BusinessID:       businessID,
		UserID:           userID,
		App:              sql.NullString{String: filter.App, Valid: filter.App != ""},
		EventPattern:     pattern,
		EventPatternAlso: also,
		IsRead:           unreadOnly(filter),
		DoneSince:        nullTime(filter.DoneSince),
		NeedsYou:         filter.NeedsYou,
		Limit:            limit,
		CursorCreatedAt:  nullTime(cursorCreatedAt),
		CursorID:         nullInt64(cursorID),
	}
	rows, err := r.queries.ListNotifications(ctx, params)
	if err != nil {
		logger.Ctx(ctx).Error("Failed to list notifications", logger.Error(err))
		return nil, err
	}

	notifications := make([]domain.Notification, 0, len(rows))
	for _, row := range rows {
		notifications = append(notifications, toDomain(sqlc.ListAppNotificationsRow(row)))
	}

	return notifications, nil
}

// CountNeedsYou is how many of the person's notifications still wait for them,
// narrowed by the filter's app, kind and unread.
func (r *Repository) CountNeedsYou(ctx context.Context, businessID, userID int64, filter domain.ListFilter) (int64, error) {
	pattern, also := kindPatterns(filter.Kind)
	return r.queries.CountNeedsYou(ctx, sqlc.CountNeedsYouParams{
		BusinessID:       businessID,
		UserID:           userID,
		App:              sql.NullString{String: filter.App, Valid: filter.App != ""},
		EventPattern:     pattern,
		EventPatternAlso: also,
		IsRead:           unreadOnly(filter),
	})
}

// kindPatterns match an event type by its last part. Kinds come from a fixed
// list, so the pattern has no wildcards of its own.
func kindPatterns(kind string) (pattern, also sql.NullString) {
	if kind == "" {
		return pattern, also
	}
	pattern = sql.NullString{String: "%." + kind, Valid: true}
	// A keyword match reads as a mention, so the Mentions view lists it.
	if kind == "mentioned" {
		also = sql.NullString{String: "%.keyword", Valid: true}
	}
	return pattern, also
}

func unreadOnly(filter domain.ListFilter) sql.NullBool {
	return sql.NullBool{Bool: false, Valid: filter.Unread}
}

// CreateEvent stores one recipient's copy of an event. It reports false when
// that recipient already has a row with the same dedupe key.
func (r *Repository) CreateEvent(ctx context.Context, n domain.Notification) (bool, error) {
	result, err := r.queries.CreateEventNotification(ctx, sqlc.CreateEventNotificationParams{
		OwnerID:      n.OwnerID,
		BusinessID:   n.BusinessID,
		UserID:       n.UserID,
		App:          n.App,
		EventType:    n.EventType,
		Title:        n.Title,
		Body:         sql.NullString{String: n.Body, Valid: n.Body != ""},
		Type:         n.Type,
		ActorID:      sql.NullInt64{Int64: n.ActorID, Valid: n.ActorID > 0},
		SubjectType:  n.SubjectType,
		SubjectID:    sql.NullInt64{Int64: n.SubjectID, Valid: n.SubjectID > 0},
		SubjectTitle: n.SubjectTitle,
		ContextLabel: n.ContextLabel,
		ContextColor: n.ContextColor,
		DedupeKey:    sql.NullString{String: n.DedupeKey, Valid: n.DedupeKey != ""},
		Link:         sql.NullString{String: n.Link, Valid: n.Link != ""},
		NeedsAction:  n.NeedsAction,
		ShowInApp:    n.ShowInApp,
		EmailWanted:  n.EmailWanted,
		EmailDueAt:   nullTime(n.EmailDueAt),
		PushWanted:   n.PushWanted,
		PushDueAt:    nullTime(n.PushDueAt),
		Breakthrough: n.Breakthrough,
	})
	if err != nil {
		return false, err
	}
	affected, err := result.RowsAffected()
	if err != nil {
		return false, err
	}
	// MySQL reports 1 for an insert and 0 for an unchanged duplicate.
	return affected == 1, nil
}

func (r *Repository) ListApp(ctx context.Context, businessID, userID int64, app string, limit, offset int32) ([]domain.Notification, int64, error) {
	total, err := r.queries.CountAppNotifications(ctx, sqlc.CountAppNotificationsParams{BusinessID: businessID, UserID: userID, App: app})
	if err != nil {
		return nil, 0, err
	}
	rows, err := r.queries.ListAppNotifications(ctx, sqlc.ListAppNotificationsParams{
		BusinessID: businessID,
		UserID:     userID,
		App:        app,
		Limit:      limit,
		Offset:     offset,
	})
	if err != nil {
		return nil, 0, err
	}
	notifications := make([]domain.Notification, 0, len(rows))
	for _, row := range rows {
		notifications = append(notifications, toDomain(row))
	}
	return notifications, total, nil
}

func (r *Repository) MarkAllAppRead(ctx context.Context, businessID, userID int64, app string) error {
	return r.queries.MarkAppNotificationsRead(ctx, sqlc.MarkAppNotificationsReadParams{BusinessID: businessID, UserID: userID, App: app})
}

func toDomain(row sqlc.ListAppNotificationsRow) domain.Notification {
	n := domain.Notification{
		ID:           row.ID,
		OwnerID:      row.OwnerID,
		BusinessID:   row.BusinessID,
		UserID:       row.UserID,
		App:          row.App,
		EventType:    row.EventType,
		Title:        row.Title,
		Body:         row.Body,
		Type:         row.Type,
		ActorID:      row.ActorID.Int64,
		SubjectType:  row.SubjectType,
		SubjectID:    row.SubjectID.Int64,
		SubjectTitle: row.SubjectTitle,
		ContextLabel: row.ContextLabel,
		ContextColor: row.ContextColor,
		IsRead:       row.IsRead,
		NeedsAction:  row.NeedsAction,
		Link:         row.Link,
	}
	if row.ResolvedAt.Valid {
		resolved := row.ResolvedAt.Time
		n.ResolvedAt = &resolved
	}
	if row.CreatedAt.Valid {
		n.CreatedAt = row.CreatedAt.Time
	}
	return n
}

// Resolve marks one of the recipient's needs-action rows done. A row that
// does not need action, or belongs to someone else, is left alone.
func (r *Repository) Resolve(ctx context.Context, businessID, userID, notificationID int64) error {
	return r.queries.ResolveNotification(ctx, sqlc.ResolveNotificationParams{
		ID:         notificationID,
		BusinessID: businessID,
		UserID:     userID,
	})
}

// ResolveSubject settles the open rows res describes and returns the
// recipients whose lists changed.
func (r *Repository) ResolveSubject(ctx context.Context, res domain.Resolution) ([]int64, error) {
	userID := sql.NullInt64{Int64: res.UserID, Valid: res.UserID > 0}
	eventType := sql.NullString{String: res.EventType, Valid: res.EventType != ""}
	subjectID := sql.NullInt64{Int64: res.SubjectID, Valid: true}
	recipients, err := r.queries.ListOpenSubjectRecipients(ctx, sqlc.ListOpenSubjectRecipientsParams{
		BusinessID: res.BusinessID, App: res.App, SubjectType: res.SubjectType, SubjectID: subjectID,
		UserID: userID, EventType: eventType,
	})
	if err != nil || len(recipients) == 0 {
		return nil, err
	}
	err = r.queries.ResolveSubjectNotifications(ctx, sqlc.ResolveSubjectNotificationsParams{
		BusinessID: res.BusinessID, App: res.App, SubjectType: res.SubjectType, SubjectID: subjectID,
		UserID: userID, EventType: eventType,
	})
	if err != nil {
		return nil, err
	}
	return recipients, nil
}

func nullTime(value *time.Time) sql.NullTime {
	if value == nil {
		return sql.NullTime{}
	}

	return sql.NullTime{Time: *value, Valid: true}
}

func nullInt64(value *int64) sql.NullInt64 {
	if value == nil {
		return sql.NullInt64{}
	}

	return sql.NullInt64{Int64: *value, Valid: true}
}

// Bulk applies one action to several of the person's notifications and
// reports how many rows it touched. Ids that are not theirs are ignored.
func (r *Repository) Bulk(ctx context.Context, businessID, userID int64, action string, ids []int64, until *time.Time) (int64, error) {
	var (
		result sql.Result
		err    error
	)
	switch action {
	case domain.BulkRead:
		result, err = r.queries.MarkNotificationsReadByIDs(ctx, sqlc.MarkNotificationsReadByIDsParams{BusinessID: businessID, UserID: userID, Ids: ids})
	case domain.BulkUnread:
		result, err = r.queries.MarkNotificationsUnreadByIDs(ctx, sqlc.MarkNotificationsUnreadByIDsParams{BusinessID: businessID, UserID: userID, Ids: ids})
	case domain.BulkDone:
		result, err = r.queries.ResolveNotificationsByIDs(ctx, sqlc.ResolveNotificationsByIDsParams{BusinessID: businessID, UserID: userID, Ids: ids})
	case domain.BulkSnooze:
		result, err = r.queries.SnoozeNotificationsByIDs(ctx, sqlc.SnoozeNotificationsByIDsParams{Until: nullTime(until), BusinessID: businessID, UserID: userID, Ids: ids})
	default:
		return 0, fmt.Errorf("notifications: unknown bulk action %q", action)
	}
	if err != nil {
		return 0, err
	}
	return result.RowsAffected()
}

func (r *Repository) MarkRead(ctx context.Context, businessID, userID, notificationID int64) error {
	err := r.queries.MarkNotificationRead(ctx, sqlc.MarkNotificationReadParams{
		ID:         notificationID,
		BusinessID: businessID,
		UserID:     userID,
	})
	if err != nil {
		logger.Ctx(ctx).Error("Failed to mark notification as read", logger.Error(err))
		return err
	}

	return nil
}

func (r *Repository) MarkAllRead(ctx context.Context, businessID, userID int64) error {
	err := r.queries.MarkAllNotificationsRead(ctx, sqlc.MarkAllNotificationsReadParams{
		BusinessID: businessID,
		UserID:     userID,
	})
	if err != nil {
		logger.Ctx(ctx).Error("Failed to mark all notifications as read", logger.Error(err))
		return err
	}

	return nil
}
