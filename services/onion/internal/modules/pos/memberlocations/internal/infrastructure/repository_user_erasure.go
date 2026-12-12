package infrastructure

import (
	"context"

	"github.com/voxire/onion/internal/modules/pos/memberlocations/internal/infrastructure/persistence/sqlc"
)

// EraseUserData removes a deleted account's location access in every
// business. Running it again finds nothing left to remove.
func (r *Repository) EraseUserData(ctx context.Context, userID int64) error {
	return sqlc.New(r.pool).DeleteMemberLocationsForErasedUser(ctx, userID)
}
