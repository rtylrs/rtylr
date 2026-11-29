package infrastructure

import (
	"context"
	"database/sql"
	"time"

	"github.com/voxire/onion/internal/modules/notifications/internal/domain"
	"github.com/voxire/onion/internal/modules/notifications/internal/infrastructure/persistence/sqlc"
)

func (r *Repository) ListUserPreferences(ctx context.Context, businessID, userID int64) ([]domain.Preference, error) {
	rows, err := r.queries.ListUserPreferences(ctx, sqlc.ListUserPreferencesParams{BusinessID: businessID, UserID: userID})
	if err != nil {
		return nil, err
	}
	out := make([]domain.Preference, 0, len(rows))
	for _, row := range rows {
		out = append(out, domain.Preference{EventType: row.EventType, Channel: row.Channel, Enabled: row.Enabled})
	}
	return out, nil
}

func (r *Repository) ListWorkspaceDefaults(ctx context.Context, businessID int64) ([]domain.Preference, error) {
	rows, err := r.queries.ListWorkspaceDefaults(ctx, businessID)
	if err != nil {
		return nil, err
	}
	out := make([]domain.Preference, 0, len(rows))
	for _, row := range rows {
		out = append(out, domain.Preference{EventType: row.EventType, Channel: row.Channel, Enabled: row.Enabled})
	}
	return out, nil
}

// ChannelEnabled resolves one person's choice for an event on a channel:
// their own, then the workspace default, then the built-in default.
func (r *Repository) ChannelEnabled(ctx context.Context, businessID, userID int64, eventType, channel string) (bool, error) {
	own, err := r.queries.GetUserPreference(ctx, sqlc.GetUserPreferenceParams{
		BusinessID: businessID, UserID: userID, EventType: eventType, Channel: channel,
	})
	if err != nil {
		return false, err
	}
	if len(own) > 0 {
		return own[0], nil
	}
	workspace, err := r.queries.GetWorkspaceDefault(ctx, sqlc.GetWorkspaceDefaultParams{
		BusinessID: businessID, EventType: eventType, Channel: channel,
	})
	if err != nil {
		return false, err
	}
	if len(workspace) > 0 {
		return workspace[0], nil
	}
	return domain.BuiltInDefault(eventType, channel), nil
}

// SaveUserPreferences stores several choices at once, so a page save is all
// or nothing.
func (r *Repository) SaveUserPreferences(ctx context.Context, businessID, userID int64, prefs []domain.Preference) error {
	return r.inTx(ctx, func(q *sqlc.Queries) error {
		for _, p := range prefs {
			if err := q.UpsertUserPreference(ctx, sqlc.UpsertUserPreferenceParams{
				BusinessID: businessID, UserID: userID, EventType: p.EventType, Channel: p.Channel, Enabled: p.Enabled,
			}); err != nil {
				return err
			}
		}
		return nil
	})
}

func (r *Repository) SaveWorkspaceDefaults(ctx context.Context, businessID, updatedBy int64, prefs []domain.Preference) error {
	return r.inTx(ctx, func(q *sqlc.Queries) error {
		for _, p := range prefs {
			if err := q.UpsertWorkspaceDefault(ctx, sqlc.UpsertWorkspaceDefaultParams{
				BusinessID: businessID, EventType: p.EventType, Channel: p.Channel, Enabled: p.Enabled,
				UpdatedBy: sql.NullInt64{Int64: updatedBy, Valid: updatedBy > 0},
			}); err != nil {
				return err
			}
		}
		return nil
	})
}

func (r *Repository) ResetUserPreferences(ctx context.Context, businessID, userID int64) error {
	return r.queries.DeleteUserPreferences(ctx, sqlc.DeleteUserPreferencesParams{BusinessID: businessID, UserID: userID})
}

func (r *Repository) GetDeliverySettings(ctx context.Context, businessID, userID int64) (domain.DeliverySettings, error) {
	rows, err := r.queries.GetDeliverySettings(ctx, sqlc.GetDeliverySettingsParams{BusinessID: businessID, UserID: userID})
	if err != nil {
		return domain.DeliverySettings{}, err
	}
	if len(rows) == 0 {
		return domain.DefaultDeliverySettings(), nil
	}
	row := rows[0]
	return domain.DeliverySettings{
		EmailMode:    row.EmailMode,
		DigestTime:   row.DigestTime,
		Timezone:     row.Timezone,
		QuietEnabled: row.QuietEnabled,
		QuietStart:   row.QuietStart,
		QuietEnd:     row.QuietEnd,
		QuietDays:    uint8(row.QuietDays), // #nosec G115 -- the column only holds 0-127, checked on save.
		PausedUntil:  timePtr(row.PausedUntil),
	}, nil
}

// SetPausedUntil pauses email and push until a time, or resumes them with
// nil, and moves anything held for later than the new end up to it.
func (r *Repository) SetPausedUntil(ctx context.Context, businessID, userID int64, until *time.Time, releaseAt time.Time) error {
	return r.inTx(ctx, func(q *sqlc.Queries) error {
		if err := q.SetPausedUntil(ctx, sqlc.SetPausedUntilParams{
			BusinessID: businessID, UserID: userID, PausedUntil: nullTime(until),
		}); err != nil {
			return err
		}
		if err := q.ReleaseHeldEmail(ctx, sqlc.ReleaseHeldEmailParams{
			Due: releaseAt, BusinessID: businessID, UserID: userID, HeldAfter: sql.NullTime{Time: releaseAt, Valid: true},
		}); err != nil {
			return err
		}
		return q.ReleaseHeldPush(ctx, sqlc.ReleaseHeldPushParams{
			Due: releaseAt, BusinessID: businessID, UserID: userID, HeldAfter: sql.NullTime{Time: releaseAt, Valid: true},
		})
	})
}

func timePtr(t sql.NullTime) *time.Time {
	if !t.Valid {
		return nil
	}
	v := t.Time.UTC()
	return &v
}

func (r *Repository) SaveDeliverySettings(ctx context.Context, businessID, userID int64, s domain.DeliverySettings) error {
	return r.queries.UpsertDeliverySettings(ctx, sqlc.UpsertDeliverySettingsParams{
		BusinessID:   businessID,
		UserID:       userID,
		EmailMode:    s.EmailMode,
		DigestTime:   s.DigestTime,
		Timezone:     s.Timezone,
		QuietEnabled: s.QuietEnabled,
		QuietStart:   s.QuietStart,
		QuietEnd:     s.QuietEnd,
		QuietDays:    int16(s.QuietDays),
	})
}

func (r *Repository) ListMutes(ctx context.Context, businessID, userID int64) ([]domain.Mute, error) {
	rows, err := r.queries.ListMutes(ctx, sqlc.ListMutesParams{BusinessID: businessID, UserID: userID})
	if err != nil {
		return nil, err
	}
	out := make([]domain.Mute, 0, len(rows))
	for _, row := range rows {
		out = append(out, domain.Mute{
			App: row.App, SubjectType: row.SubjectType, SubjectID: row.SubjectID,
			SubjectTitle: row.SubjectTitle, ContextLabel: row.ContextLabel, CreatedAt: row.CreatedAt,
		})
	}
	return out, nil
}

func (r *Repository) IsMuted(ctx context.Context, businessID, userID int64, app, subjectType string, subjectID int64) (bool, error) {
	count, err := r.queries.IsMuted(ctx, sqlc.IsMutedParams{
		BusinessID: businessID, UserID: userID, App: app, SubjectType: subjectType, SubjectID: subjectID,
	})
	return count > 0, err
}

// MuteNotificationSubject mutes the record one of the person's notifications
// is about. It reports false when that notification is not theirs or is not
// about a record; muting twice is not an error.
func (r *Repository) MuteNotificationSubject(ctx context.Context, businessID, userID, notificationID int64) (bool, error) {
	if _, err := r.queries.MuteNotificationSubject(ctx, sqlc.MuteNotificationSubjectParams{
		ID: notificationID, BusinessID: businessID, UserID: userID,
	}); err != nil {
		return false, err
	}
	// INSERT IGNORE reports 0 rows for a repeat as well as for a stranger's
	// notification, so check the row itself.
	n, err := r.queries.GetNotificationSubject(ctx, sqlc.GetNotificationSubjectParams{
		ID: notificationID, BusinessID: businessID, UserID: userID,
	})
	if err != nil || len(n) == 0 {
		return false, err
	}
	return n[0].SubjectType != "" && n[0].SubjectID.Valid, nil
}

func (r *Repository) Unmute(ctx context.Context, businessID, userID int64, app, subjectType string, subjectID int64) error {
	return r.queries.DeleteMute(ctx, sqlc.DeleteMuteParams{
		BusinessID: businessID, UserID: userID, App: app, SubjectType: subjectType, SubjectID: subjectID,
	})
}

// Snooze hides one of the person's notifications until a time, or brings it
// back now when until is nil. It reports false when the notification is not
// theirs.
func (r *Repository) Snooze(ctx context.Context, businessID, userID, notificationID int64, until *time.Time) (bool, error) {
	result, err := r.queries.SnoozeNotification(ctx, sqlc.SnoozeNotificationParams{
		Until: nullTime(until), ID: notificationID, BusinessID: businessID, UserID: userID,
	})
	if err != nil {
		return false, err
	}
	affected, err := result.RowsAffected()
	if err != nil {
		return false, err
	}
	if affected > 0 {
		return true, nil
	}
	// MySQL reports 0 when nothing changed, so check the row is theirs.
	n, err := r.queries.GetNotificationSubject(ctx, sqlc.GetNotificationSubjectParams{
		ID: notificationID, BusinessID: businessID, UserID: userID,
	})
	return len(n) > 0, err
}

func (r *Repository) ListSnoozed(ctx context.Context, businessID, userID int64) ([]domain.Notification, error) {
	rows, err := r.queries.ListSnoozedNotifications(ctx, sqlc.ListSnoozedNotificationsParams{BusinessID: businessID, UserID: userID})
	if err != nil {
		return nil, err
	}
	out := make([]domain.Notification, 0, len(rows))
	for _, row := range rows {
		n := domain.Notification{
			ID: row.ID, BusinessID: businessID, UserID: userID, App: row.App, Title: row.Title,
			SubjectType: row.SubjectType, SubjectID: row.SubjectID.Int64,
			SubjectTitle: row.SubjectTitle, ContextLabel: row.ContextLabel,
		}
		if row.SnoozedUntil.Valid {
			until := row.SnoozedUntil.Time
			n.SnoozedUntil = &until
		}
		out = append(out, n)
	}
	return out, nil
}

func (r *Repository) inTx(ctx context.Context, fn func(*sqlc.Queries) error) error {
	tx, err := r.db.BeginTx(ctx, nil)
	if err != nil {
		return err
	}
	if err := fn(r.queries.WithTx(tx)); err != nil {
		_ = tx.Rollback()
		return err
	}
	return tx.Commit()
}
