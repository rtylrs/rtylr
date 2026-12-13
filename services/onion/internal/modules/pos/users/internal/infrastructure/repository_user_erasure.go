package infrastructure

import (
	"context"

	"github.com/voxire/onion/internal/modules/pos/users/internal/infrastructure/persistence/sqlc"
)

// EraseUserData deactivates a deleted account's POS roster rows in every
// business. The rows stay for order history. Running it again changes nothing.
func (r *Repository) EraseUserData(ctx context.Context, userID int64) error {
	return sqlc.New(r.pool).DeactivatePOSUsersForErasedUser(ctx, userID)
}
