package infrastructure

import "context"

// EraseUserData removes a deleted account from every workspace and project,
// and deletes its notifications and personal Flow state, in every business.
// Each step is a plain delete, so running it again finds nothing left.
func (r *Repository) EraseUserData(ctx context.Context, userID int64) error {
	for _, erase := range []func(context.Context, int64) error{
		r.queries.DeleteWorkspaceMembershipsForErasedUser,
		r.queries.DeleteProjectMembershipsForErasedUser,
		r.queries.DeleteNotificationsForErasedUser,
		r.queries.DeleteUserSettingsForErasedUser,
		r.queries.DeleteTaskFocusPinsForErasedUser,
	} {
		if err := erase(ctx, userID); err != nil {
			return err
		}
	}
	return nil
}
