-- name: CountPushSubscriptions :one
SELECT COUNT(*)
FROM pager_push_subscriptions
WHERE business_id = ? AND ticket_id = ?;

-- name: SavePushSubscription :exec
INSERT INTO pager_push_subscriptions (business_id, ticket_id, endpoint, endpoint_hash, p256dh, auth, created_at)
VALUES (?, ?, ?, ?, ?, ?, ?)
ON DUPLICATE KEY UPDATE p256dh = VALUES(p256dh), auth = VALUES(auth);

-- name: ListPushSubscriptions :many
SELECT id, business_id, ticket_id, endpoint, p256dh, auth
FROM pager_push_subscriptions
WHERE business_id = ? AND ticket_id = ?
ORDER BY id;

-- name: DeletePushSubscription :exec
DELETE FROM pager_push_subscriptions
WHERE id = ? AND business_id = ?;

-- name: DeleteTicketPushSubscriptions :exec
DELETE FROM pager_push_subscriptions
WHERE business_id = ? AND ticket_id = ?;

-- A walk-in ticket's subscriptions are stale after open_since; those of a ticket
-- that follows an order live until order_since.
-- name: DeleteStalePushSubscriptions :exec
DELETE FROM pager_push_subscriptions
WHERE pager_push_subscriptions.created_at < sqlc.arg(open_since)
  AND (pager_push_subscriptions.created_at < sqlc.arg(order_since) OR pager_push_subscriptions.ticket_id NOT IN (
    SELECT t.id FROM pager_tickets t WHERE t.pos_order_id IS NOT NULL AND t.created_at >= sqlc.arg(order_since)))
LIMIT 500;

-- The open tickets of a business that some browser follows by push.
-- Subscriptions are kept only while their ticket is open.
-- name: ListPushTicketIDs :many
SELECT DISTINCT ticket_id
FROM pager_push_subscriptions
WHERE business_id = ? AND created_at >= sqlc.arg(open_since);
