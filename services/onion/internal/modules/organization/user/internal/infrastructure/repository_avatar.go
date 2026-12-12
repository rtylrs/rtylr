package infrastructure

import (
	"context"
	"database/sql"

	"github.com/voxire/onion/internal/modules/organization/user/internal/domain"
	"github.com/voxire/onion/internal/modules/organization/user/internal/infrastructure/persistence/sqlc"
)

// GetUserAvatar returns the stored avatar, or nil for the default or for a
// value that cannot be read.
func (r *Repository) GetUserAvatar(ctx context.Context, userID int64) (*domain.Avatar, error) {
	stored, err := r.queries.GetUserAvatar(ctx, userID)
	if err != nil {
		return nil, err
	}
	return decodeAvatar(stored.String), nil
}

// SetUserAvatar stores the avatar; nil clears it back to the default.
func (r *Repository) SetUserAvatar(ctx context.Context, userID int64, avatar *domain.Avatar) error {
	stored := ""
	if avatar != nil {
		encoded, err := encodeAvatar(*avatar)
		if err != nil {
			return err
		}
		stored = encoded
	}
	return r.queries.SetUserAvatar(ctx, sqlc.SetUserAvatarParams{
		Avatar: sql.NullString{String: stored, Valid: stored != ""},
		ID:     userID,
	})
}

// ListBusinessUserAvatars returns user id to stored avatar for the business's
// owner and active members who chose one that can be read.
func (r *Repository) ListBusinessUserAvatars(ctx context.Context, businessID int64) (map[int64]domain.Avatar, error) {
	rows, err := r.queries.ListBusinessUserAvatars(ctx, sqlc.ListBusinessUserAvatarsParams{
		ID:         businessID,
		BusinessID: businessID,
	})
	if err != nil {
		return nil, err
	}
	out := make(map[int64]domain.Avatar, len(rows))
	for _, row := range rows {
		if !row.Avatar.Valid {
			continue
		}
		if avatar := decodeAvatar(row.Avatar.String); avatar != nil {
			out[row.ID] = *avatar
		}
	}
	return out, nil
}
