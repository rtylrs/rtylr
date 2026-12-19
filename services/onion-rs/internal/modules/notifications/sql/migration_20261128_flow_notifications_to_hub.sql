-- The Flow inbox now reads the shared hub store, so existing Flow inbox rows
-- are copied there with app = 'flow'. A row's business comes from its
-- workspace, or from its task when it has no workspace; rows with neither
-- cannot be scoped to a business and are left behind. The per-row dedupe key
-- makes a re-run skip what was already copied. flow_notifications itself is
-- left in place and dropped in a later release.

INSERT INTO hub_notifications (
    owner_id, business_id, user_id, app, event_type, title, body, type,
    actor_id, subject_type, subject_id, subject_title, context_label, context_color,
    dedupe_key, is_read, link, created_at
)
SELECT
    b.owner_id,
    b.id,
    n.user_id,
    'flow',
    CASE n.type
        WHEN 'assigned' THEN 'flow.task.assigned'
        WHEN 'mention' THEN 'flow.task.mentioned'
        WHEN 'comment' THEN 'flow.task.commented'
        WHEN 'status_change' THEN 'flow.task.status_changed'
        WHEN 'due_soon' THEN 'flow.task.due_soon'
    END,
    LEFT(n.title, 255),
    n.description,
    n.type,
    n.actor_id,
    IF(n.task_id IS NULL, '', 'task'),
    n.task_id,
    LEFT(COALESCE(n.task_title, ''), 500),
    COALESCE(n.project, ''),
    COALESCE(n.project_color, ''),
    CONCAT('flow-legacy:', n.id),
    COALESCE(n.is_read, 0),
    IF(n.task_id IS NULL, NULL, CONCAT('https://portal.rtylr.com/flow/task/', n.task_id)),
    n.created_at
FROM flow_notifications n
LEFT JOIN flow_workspaces w ON w.id = n.workspace_id
LEFT JOIN flow_tasks t ON t.id = n.task_id
JOIN businesses b ON b.id = COALESCE(NULLIF(w.business_id, 0), NULLIF(t.business_id, 0))
ON DUPLICATE KEY UPDATE id = hub_notifications.id;
