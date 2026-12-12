package infrastructure

import (
	"context"
	"math"
)

// EraseUserData deletes a deleted account's Caret history: reply feedback,
// messages and summaries, then the sessions they belong to, then memory.
// Each step is a plain delete, so running it again finds nothing left.
func (r *Repository) EraseUserData(ctx context.Context, userID int64) error {
	// Caret stores user ids in INT columns, so an id outside that range owns
	// no rows here.
	if userID < math.MinInt32 || userID > math.MaxInt32 {
		return nil
	}
	id := int32(userID)
	for _, erase := range []func(context.Context, int32) error{
		r.queries.DeleteReplyFeedbackForErasedUser,
		r.queries.DeleteConversationMessagesForErasedUser,
		r.queries.DeleteConversationSummariesForErasedUser,
		r.queries.DeleteChatSessionsForErasedUser,
		r.queries.DeleteUserMemoryForErasedUser,
	} {
		if err := erase(ctx, id); err != nil {
			return err
		}
	}
	return nil
}
