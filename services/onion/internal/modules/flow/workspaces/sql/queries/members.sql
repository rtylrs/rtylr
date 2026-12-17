-- name: CountWorkspaceMembers :one
SELECT COUNT(*) FROM flow_workspace_members WHERE workspace_id = ?;

-- name: ListWorkspaceMembers :many
SELECT
    wm.id, wm.workspace_id, wm.user_id, wm.role, wm.joined_at,
    w.business_id
FROM flow_workspace_members wm
JOIN flow_workspaces w ON w.id = wm.workspace_id
WHERE wm.workspace_id = ?
ORDER BY wm.joined_at ASC
LIMIT ? OFFSET ?;

-- name: UpdateWorkspaceMemberRole :execrows
UPDATE flow_workspace_members
SET role = ?
WHERE workspace_id = ? AND user_id = ?;

-- The tenant filter is load-bearing, not defensive. flow_workspaces is
-- business-scoped and GetWorkspacesByOwner reads it by business_id, so a lookup
-- on owner_id alone can hand back another business's personal workspace and
-- CreatePersonalWorkspace will treat it as already done. #703 fixed the INSERT
-- to write a real business_id but left this lookup unscoped, which is why
-- TestWorkspaces_CreatePersonalWorkspace_Idempotent fails intermittently.
-- name: GetPersonalWorkspaceByOwner :one
SELECT id
FROM flow_workspaces
WHERE owner_id = ? AND business_id = ? AND (is_personal = TRUE OR is_default = TRUE)
ORDER BY is_personal DESC, is_default DESC, id ASC
LIMIT 1;

-- name: CreatePersonalWorkspace :execresult
INSERT INTO flow_workspaces (owner_id, business_id, name, icon, color, is_default, is_personal, created_by)
VALUES (?, ?, 'Personal', '🏠', '#64C5B9', TRUE, TRUE, ?);

-- name: CountProjectMembers :one
SELECT COUNT(*) FROM flow_project_members WHERE project_id = ?;

-- name: ListProjectMembers :many
SELECT
    pm.id, pm.project_id, pm.user_id, pm.role, pm.joined_at,
    w.business_id
FROM flow_project_members pm
JOIN flow_projects w ON w.id = pm.project_id
WHERE pm.project_id = ?
ORDER BY pm.joined_at ASC
LIMIT ? OFFSET ?;

-- The member statements below write nothing when the project is not in the
-- business. The service has already checked the caller's role there; this is the
-- second line. They read a project's business as GetProjectProxyFacts does.

-- name: AddProjectMember :execresult
INSERT INTO flow_project_members (project_id, user_id, role)
SELECT p.id, CAST(sqlc.arg(user_id) AS SIGNED), CAST(sqlc.arg(role) AS CHAR)
FROM flow_projects p
LEFT JOIN flow_workspaces w ON w.id = p.workspace_id
WHERE p.id = sqlc.arg(project_id)
  AND CASE
        WHEN p.business_id = 0 OR (p.is_personal AND p.business_id = p.owner_id)
            THEN COALESCE(w.business_id, 0)
        ELSE p.business_id
      END IN (0, CAST(sqlc.arg(business_id) AS SIGNED))
ON DUPLICATE KEY UPDATE role = VALUES(role);

-- name: RemoveProjectMember :execrows
DELETE FROM flow_project_members
WHERE project_id = sqlc.arg(project_id) AND user_id = sqlc.arg(user_id)
  AND EXISTS (SELECT 1 FROM flow_projects p
              LEFT JOIN flow_workspaces w ON w.id = p.workspace_id
              WHERE p.id = flow_project_members.project_id
                AND CASE
                      WHEN p.business_id = 0 OR (p.is_personal AND p.business_id = p.owner_id)
                          THEN COALESCE(w.business_id, 0)
                      ELSE p.business_id
                    END IN (0, CAST(sqlc.arg(business_id) AS SIGNED)));

-- name: UpdateProjectMemberRole :execrows
UPDATE flow_project_members
SET role = sqlc.arg(role)
WHERE project_id = sqlc.arg(project_id) AND user_id = sqlc.arg(user_id)
  AND EXISTS (SELECT 1 FROM flow_projects p
              LEFT JOIN flow_workspaces w ON w.id = p.workspace_id
              WHERE p.id = flow_project_members.project_id
                AND CASE
                      WHEN p.business_id = 0 OR (p.is_personal AND p.business_id = p.owner_id)
                          THEN COALESCE(w.business_id, 0)
                      ELSE p.business_id
                    END IN (0, CAST(sqlc.arg(business_id) AS SIGNED)));

-- name: GetProjectMemberRoleInBusiness :one
-- Tells a member statement that changed nothing apart from one that matched
-- nothing.
SELECT pm.role
FROM flow_project_members pm
JOIN flow_projects p ON p.id = pm.project_id
LEFT JOIN flow_workspaces w ON w.id = p.workspace_id
WHERE pm.project_id = sqlc.arg(project_id) AND pm.user_id = sqlc.arg(user_id)
  AND CASE
        WHEN p.business_id = 0 OR (p.is_personal AND p.business_id = p.owner_id)
            THEN COALESCE(w.business_id, 0)
        ELSE p.business_id
      END IN (0, CAST(sqlc.arg(business_id) AS SIGNED));

-- name: TransferProjectOwnership :execrows
-- An old My Tasks bucket holds its owner's user id as its business, which only
-- reads right beside that owner, so it takes the real business here.
UPDATE flow_projects
SET business_id = CASE
        WHEN is_personal AND business_id = owner_id THEN CAST(sqlc.arg(stamped_business_id) AS SIGNED)
        ELSE business_id
    END,
    owner_id = sqlc.arg(new_owner_id)
WHERE id = sqlc.arg(id) AND owner_id = sqlc.arg(caller_id)
  AND CASE
        WHEN business_id = 0 OR (is_personal AND business_id = owner_id)
            THEN COALESCE((SELECT w.business_id FROM flow_workspaces w WHERE w.id = flow_projects.workspace_id), 0)
        ELSE business_id
      END IN (0, CAST(sqlc.arg(business_id) AS SIGNED));

-- name: MoveProject :exec
UPDATE flow_projects
SET workspace_id = ?
WHERE id = ? AND owner_id = ? AND business_id = ?;

-- name: GetUserWorkspaceRole :one
SELECT role
FROM flow_workspace_members
WHERE workspace_id = ? AND user_id = ?
LIMIT 1;

-- name: GetProjectMemberRole :one
SELECT role
FROM flow_project_members
WHERE project_id = ? AND user_id = ?
LIMIT 1;

-- name: GetWorkspaceOwner :one
SELECT owner_id, business_id
FROM flow_workspaces
WHERE id = ?
LIMIT 1;
