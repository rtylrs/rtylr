package infrastructure

import (
	"context"
	"database/sql"
	"time"

	"github.com/voxire/onion/internal/modules/notifications/internal/domain"
	"github.com/voxire/onion/internal/modules/notifications/internal/infrastructure/persistence/sqlc"
	"github.com/voxire/onion/internal/platform/securekey"
)

// ListDuePushRows returns rows whose push is due at now.
func (r *Repository) ListDuePushRows(ctx context.Context, now time.Time, limit int32) ([]domain.EmailRow, error) {
	rows, err := r.queries.ListDuePushRows(ctx, sqlc.ListDuePushRowsParams{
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

func (r *Repository) ClaimPushRows(ctx context.Context, ids []int64, at time.Time) (int64, error) {
	if len(ids) == 0 {
		return 0, nil
	}
	result, err := r.queries.ClaimPushRows(ctx, sqlc.ClaimPushRowsParams{At: sql.NullTime{Time: at, Valid: true}, Ids: ids})
	if err != nil {
		return 0, err
	}
	return result.RowsAffected()
}

func (r *Repository) ReleasePushRows(ctx context.Context, ids []int64) error {
	if len(ids) == 0 {
		return nil
	}
	return r.queries.ReleasePushRows(ctx, ids)
}

func (r *Repository) DropPushDue(ctx context.Context, ids []int64) error {
	if len(ids) == 0 {
		return nil
	}
	return r.queries.DropPushDue(ctx, ids)
}

func (r *Repository) DeferPushDue(ctx context.Context, ids []int64, due time.Time) error {
	if len(ids) == 0 {
		return nil
	}
	return r.queries.DeferPushDue(ctx, sqlc.DeferPushDueParams{Due: sql.NullTime{Time: due, Valid: true}, Ids: ids})
}

// SavePushSubscription stores a device for the person, or refreshes it when
// the same browser subscribes again, and takes it away from anyone else who
// had it.
func (r *Repository) SavePushSubscription(ctx context.Context, userID int64, sub domain.PushSubscription) error {
	hash := securekey.Hash(sub.Endpoint)
	return r.inTx(ctx, func(q *sqlc.Queries) error {
		if err := q.DeletePushEndpointForOthers(ctx, sqlc.DeletePushEndpointForOthersParams{EndpointHash: hash, UserID: userID}); err != nil {
			return err
		}
		return q.UpsertPushSubscription(ctx, sqlc.UpsertPushSubscriptionParams{
			UserID: userID, Endpoint: sub.Endpoint, EndpointHash: hash, P256dh: sub.P256dh, Auth: sub.Auth,
		})
	})
}

// ListPushSubscriptions returns a person's devices, most recently seen first.
func (r *Repository) ListPushSubscriptions(ctx context.Context, userID int64) ([]domain.PushSubscription, error) {
	rows, err := r.queries.ListPushSubscriptions(ctx, userID)
	if err != nil {
		return nil, err
	}
	out := make([]domain.PushSubscription, 0, len(rows))
	for _, row := range rows {
		out = append(out, domain.PushSubscription{ID: row.ID, Endpoint: row.Endpoint, P256dh: row.P256dh, Auth: row.Auth})
	}
	return out, nil
}

// RemovePushSubscription forgets one of the person's devices by its endpoint.
func (r *Repository) RemovePushSubscription(ctx context.Context, userID int64, endpoint string) error {
	return r.queries.DeletePushSubscription(ctx, sqlc.DeletePushSubscriptionParams{
		UserID: userID, EndpointHash: securekey.Hash(endpoint),
	})
}

func (r *Repository) DeletePushSubscriptionByID(ctx context.Context, id int64) error {
	return r.queries.DeletePushSubscriptionByID(ctx, id)
}
