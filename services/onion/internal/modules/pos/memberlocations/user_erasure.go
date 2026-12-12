package memberlocations

import "context"

// EraseUserData erases what this module holds for a deleted account, across
// every business. The console calls it before deleting the user; it is
// idempotent, so a retry after a failure finishes the job.
func (m *Module) EraseUserData(ctx context.Context, userID int64) error {
	return m.service.EraseUserData(ctx, userID)
}
