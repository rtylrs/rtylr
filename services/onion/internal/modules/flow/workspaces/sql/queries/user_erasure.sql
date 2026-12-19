-- A deleted account leaves every workspace and project it belonged to, and
-- loses its notifications and personal Flow state, in every business.

-- name: DeleteWorkspaceMembershipsForErasedUser :exec
DELETE FROM flow_workspace_members WHERE user_id = ?;

-- name: DeleteProjectMembershipsForErasedUser :exec
DELETE FROM flow_project_members WHERE user_id = ?;

-- name: DeleteNotificationsForErasedUser :exec
DELETE FROM flow_notifications WHERE user_id = ?;

-- name: DeleteUserSettingsForErasedUser :exec
DELETE FROM flow_user_settings WHERE user_id = ?;

-- name: DeleteTaskFocusPinsForErasedUser :exec
DELETE FROM flow_task_focus_pins WHERE user_id = ?;
