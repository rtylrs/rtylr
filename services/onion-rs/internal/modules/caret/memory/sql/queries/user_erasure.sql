-- A deleted account's Caret history goes. Messages and summaries are removed
-- before the sessions they belong to.

-- name: DeleteReplyFeedbackForErasedUser :exec
DELETE FROM caret_reply_feedback WHERE user_id = ?;

-- name: DeleteConversationMessagesForErasedUser :exec
DELETE FROM conversation_messages WHERE user_id = ?;

-- name: DeleteConversationSummariesForErasedUser :exec
DELETE FROM conversation_summaries WHERE user_id = ?;

-- name: DeleteChatSessionsForErasedUser :exec
DELETE FROM chat_sessions WHERE user_id = ?;

-- name: DeleteUserMemoryForErasedUser :exec
DELETE FROM user_memory WHERE user_id = ?;
