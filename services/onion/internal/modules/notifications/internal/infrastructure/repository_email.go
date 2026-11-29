package infrastructure

import (
	"context"
	"database/sql"
	"time"

	"github.com/voxire/onion/internal/modules/notifications/internal/domain"
	"github.com/voxire/onion/internal/modules/notifications/internal/infrastructure/persistence/sqlc"
)

func emailRow(id, businessID, userID int64, app, eventType, title, body string, actor sql.NullInt64,
	subjectType string, subjectID sql.NullInt64, subjectTitle, contextLabel, link string,
	isRead bool, resolved, created sql.NullTime) domain.EmailRow {
	return domain.EmailRow{
		ID: id, BusinessID: businessID, UserID: userID, App: app, EventType: eventType,
		Title: title, Body: body, ActorID: actor.Int64, SubjectType: subjectType, SubjectID: subjectID.Int64,
		SubjectTitle: subjectTitle, ContextLabel: contextLabel, Link: link,
		IsRead: isRead, Resolved: resolved.Valid, CreatedAt: created.Time,
	}
}

// ListDueEmailRows returns rows whose instant email is due at now.
func (r *Repository) ListDueEmailRows(ctx context.Context, now time.Time, limit int32) ([]domain.EmailRow, error) {
	rows, err := r.queries.ListDueEmailRows(ctx, sqlc.ListDueEmailRowsParams{
		Now: sql.NullTime{Time: now, Valid: true}, Limit: limit,
	})
	if err != nil {
		return nil, err
	}
	out := make([]domain.EmailRow, 0, len(rows))
	for _, row := range rows {
		due := emailRow(row.ID, row.BusinessID, row.UserID, row.App, row.EventType, row.Title, row.Body,
			row.ActorID, row.SubjectType, row.SubjectID, row.SubjectTitle, row.ContextLabel, row.Link,
			row.IsRead, row.ResolvedAt, row.CreatedAt)
		due.Breakthrough = row.Breakthrough
		out = append(out, due)
	}
	return out, nil
}

// ClaimEmailRows marks rows as emailed and reports how many it took; rows
// already claimed are left alone.
func (r *Repository) ClaimEmailRows(ctx context.Context, ids []int64, at time.Time) (int64, error) {
	if len(ids) == 0 {
		return 0, nil
	}
	result, err := r.queries.ClaimEmailRows(ctx, sqlc.ClaimEmailRowsParams{
		At: sql.NullTime{Time: at, Valid: true}, Ids: ids,
	})
	if err != nil {
		return 0, err
	}
	return result.RowsAffected()
}

// ReleaseEmailRows undoes a claim after the email could not be queued.
func (r *Repository) ReleaseEmailRows(ctx context.Context, ids []int64) error {
	if len(ids) == 0 {
		return nil
	}
	return r.queries.ReleaseEmailRows(ctx, ids)
}

// DropEmailDue stops rows from being emailed instantly.
func (r *Repository) DropEmailDue(ctx context.Context, ids []int64) error {
	if len(ids) == 0 {
		return nil
	}
	return r.queries.DropEmailDue(ctx, ids)
}

// DeferEmailDue moves rows' instant email to a later time.
func (r *Repository) DeferEmailDue(ctx context.Context, ids []int64, due time.Time) error {
	if len(ids) == 0 {
		return nil
	}
	return r.queries.DeferEmailDue(ctx, sqlc.DeferEmailDueParams{Due: sql.NullTime{Time: due, Valid: true}, Ids: ids})
}

// ListDigestTargets returns one page of the people who chose a daily summary.
func (r *Repository) ListDigestTargets(ctx context.Context, limit, offset int32) ([]domain.DigestTarget, error) {
	rows, err := r.queries.ListDigestSettings(ctx, sqlc.ListDigestSettingsParams{Limit: limit, Offset: offset})
	if err != nil {
		return nil, err
	}
	out := make([]domain.DigestTarget, 0, len(rows))
	for _, row := range rows {
		settings := domain.DefaultDeliverySettings()
		settings.EmailMode = domain.EmailDigest
		settings.DigestTime = row.DigestTime
		settings.Timezone = row.Timezone
		settings.PausedUntil = timePtr(row.PausedUntil)
		target := domain.DigestTarget{BusinessID: row.BusinessID, UserID: row.UserID, Settings: settings}
		if row.LastDigestAt.Valid {
			last := row.LastDigestAt.Time
			target.LastDigest = &last
		}
		out = append(out, target)
	}
	return out, nil
}

// ListDigestRows returns what a daily summary covers.
func (r *Repository) ListDigestRows(ctx context.Context, businessID, userID int64, since time.Time) ([]domain.EmailRow, error) {
	rows, err := r.queries.ListDigestRows(ctx, sqlc.ListDigestRowsParams{
		BusinessID: businessID, UserID: userID, Since: sql.NullTime{Time: since, Valid: true},
	})
	if err != nil {
		return nil, err
	}
	out := make([]domain.EmailRow, 0, len(rows))
	for _, row := range rows {
		out = append(out, emailRow(row.ID, row.BusinessID, row.UserID, row.App, row.EventType, row.Title, row.Body,
			row.ActorID, row.SubjectType, row.SubjectID, row.SubjectTitle, row.ContextLabel, row.Link,
			row.IsRead, row.ResolvedAt, row.CreatedAt))
	}
	return out, nil
}

func (r *Repository) SetLastDigest(ctx context.Context, businessID, userID int64, at time.Time) error {
	return r.queries.SetLastDigest(ctx, sqlc.SetLastDigestParams{
		LastDigestAt: sql.NullTime{Time: at, Valid: true}, BusinessID: businessID, UserID: userID,
	})
}

// Language is the language a person reads RTYLR in; empty when not known.
func (r *Repository) Language(ctx context.Context, userID int64) (string, error) {
	rows, err := r.queries.GetProfileLanguage(ctx, userID)
	if err != nil || len(rows) == 0 {
		return "", err
	}
	return rows[0], nil
}

func (r *Repository) SetLanguage(ctx context.Context, userID int64, language string) error {
	return r.queries.UpsertProfileLanguage(ctx, sqlc.UpsertProfileLanguageParams{UserID: userID, Language: language})
}

// SaveUnsubscribeToken stores the hash of a new "stop emails like this" link.
func (r *Repository) SaveUnsubscribeToken(ctx context.Context, tokenHash string, u domain.Unsubscribe) error {
	return r.queries.InsertUnsubscribeToken(ctx, sqlc.InsertUnsubscribeTokenParams{
		TokenHash: tokenHash, BusinessID: u.BusinessID, UserID: u.UserID, EventType: u.EventType,
	})
}

// FindUnsubscribeToken looks up a link issued after notBefore.
func (r *Repository) FindUnsubscribeToken(ctx context.Context, tokenHash string, notBefore time.Time) (domain.Unsubscribe, bool, error) {
	rows, err := r.queries.GetUnsubscribeToken(ctx, sqlc.GetUnsubscribeTokenParams{TokenHash: tokenHash, NotBefore: notBefore})
	if err != nil || len(rows) == 0 {
		return domain.Unsubscribe{}, false, err
	}
	return domain.Unsubscribe{BusinessID: rows[0].BusinessID, UserID: rows[0].UserID, EventType: rows[0].EventType}, true, nil
}

func (r *Repository) DeleteUnsubscribeTokensBefore(ctx context.Context, before time.Time) error {
	return r.queries.DeleteOldUnsubscribeTokens(ctx, before)
}
