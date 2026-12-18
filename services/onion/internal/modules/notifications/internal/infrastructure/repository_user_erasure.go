package infrastructure

import "context"

// EraseUserData deletes a deleted account's notifications in every business.
// Running it again finds nothing left to delete.
func (r *Repository) EraseUserData(ctx context.Context, userID int64) error {
	return r.queries.DeleteNotificationsForErasedUser(ctx, userID)
}
