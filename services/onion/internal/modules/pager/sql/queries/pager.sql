-- open_since is the creation time before which a labelled ticket no longer
-- counts as open, unlabelled_since the same for a ticket nobody labelled.

-- name: GetSettings :one
SELECT enabled, label_mode, review_url, prep_minutes, customer_numbers, ringtone,
       menu_orders, menu_order_types, counter_orders, orders_per_15min, busy_extra_minutes, busy_until
FROM pager_settings
WHERE business_id = ?;

-- name: UpsertSettings :exec
INSERT INTO pager_settings (business_id, enabled, label_mode, review_url, prep_minutes, customer_numbers, ringtone,
  menu_orders, menu_order_types, counter_orders, orders_per_15min, busy_extra_minutes, busy_until)
VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
ON DUPLICATE KEY UPDATE enabled = VALUES(enabled), label_mode = VALUES(label_mode),
  review_url = VALUES(review_url), prep_minutes = VALUES(prep_minutes),
  customer_numbers = VALUES(customer_numbers), ringtone = VALUES(ringtone),
  menu_orders = VALUES(menu_orders), menu_order_types = VALUES(menu_order_types),
  counter_orders = VALUES(counter_orders), orders_per_15min = VALUES(orders_per_15min),
  busy_extra_minutes = VALUES(busy_extra_minutes), busy_until = VALUES(busy_until);

-- name: CreateTicket :execresult
INSERT INTO pager_tickets (business_id, match_number, status, source, public_token, phone_linked, created_at)
VALUES (?, ?, 'waiting', 'customer', ?, TRUE, ?);

-- A customer who typed their receipt number: labelled from the start.
-- uk_pager_tickets_open_number refuses a number that already has an open ticket.
-- name: CreateNumberTicket :execresult
INSERT INTO pager_tickets (business_id, number, label, label_kind, status, source, public_token, phone_linked, created_at, expected_ready_at)
VALUES (?, ?, ?, 'number', 'waiting', 'customer', ?, TRUE, ?, ?);

-- name: CountOpenTickets :one
SELECT COUNT(*)
FROM pager_tickets
WHERE business_id = ? AND status IN ('waiting', 'ready') AND created_at >= sqlc.arg(open_since)
  AND (label_kind IS NOT NULL OR created_at >= sqlc.arg(unlabelled_since));

-- name: ListOpenMatchCodes :many
SELECT COALESCE(match_number, match_word, match_code, '') AS code
FROM pager_tickets
WHERE business_id = ? AND status IN ('waiting', 'ready') AND label_kind IS NULL
  AND created_at >= sqlc.arg(unlabelled_since);

-- Expiring goes through a plain read first: an UPDATE over the venue's range
-- of open tickets would lock it against the scans inserting into it, and a
-- rush of scans then deadlocks.
-- name: ListStaleUnlabelledTicketIDs :many
SELECT id
FROM pager_tickets
WHERE business_id = ? AND status IN ('waiting', 'ready') AND label_kind IS NULL
  AND created_at < sqlc.arg(unlabelled_since);

-- name: ExpireStaleUnlabelledTicket :exec
UPDATE pager_tickets
SET status = 'expired'
WHERE id = ? AND business_id = ? AND status IN ('waiting', 'ready') AND label_kind IS NULL
  AND created_at < sqlc.arg(unlabelled_since);

-- name: ListPagerBusinessIDs :many
SELECT business_id
FROM pager_settings;

-- name: ListStaleLabelledTicketIDs :many
SELECT id
FROM pager_tickets
WHERE business_id = ? AND status IN ('waiting', 'ready') AND label_kind IS NOT NULL
  AND pos_order_id IS NULL AND created_at < sqlc.arg(open_since);

-- name: ExpireStaleLabelledTicket :exec
UPDATE pager_tickets
SET status = 'expired'
WHERE id = ? AND business_id = ? AND status IN ('waiting', 'ready') AND label_kind IS NOT NULL
  AND pos_order_id IS NULL AND created_at < sqlc.arg(open_since);

-- name: ListStaleOrderTicketIDs :many
SELECT id
FROM pager_tickets
WHERE business_id = ? AND status IN ('waiting', 'ready') AND pos_order_id IS NOT NULL
  AND created_at < sqlc.arg(order_since);

-- name: ExpireStaleOrderTicket :exec
UPDATE pager_tickets
SET status = 'expired'
WHERE id = ? AND business_id = ? AND status IN ('waiting', 'ready') AND pos_order_id IS NOT NULL
  AND created_at < sqlc.arg(order_since);

-- name: ExpireStaleTicket :exec
UPDATE pager_tickets
SET status = 'expired'
WHERE business_id = ? AND open_number = ? AND created_at < sqlc.arg(open_since);

-- A ticket that follows an order stays open from order_since, far longer
-- than a walk-in phone.
-- name: ListOpenTickets :many
SELECT id, business_id, label, label_kind, match_code, match_word, match_number, status, public_token,
       created_at, ready_at, reminded_at, acknowledged_at, expected_ready_at, phone_seen_at,
       source, pos_order_id, order_status, fulfillment, alert_at, accepted_at, cancel_reason
FROM pager_tickets
WHERE business_id = ? AND status IN ('waiting', 'ready')
  AND ((pos_order_id IS NULL AND created_at >= sqlc.arg(open_since)
        AND (label_kind IS NOT NULL OR created_at >= sqlc.arg(unlabelled_since)))
    OR (pos_order_id IS NOT NULL AND created_at >= sqlc.arg(order_since)))
ORDER BY id;

-- name: GetTicket :one
SELECT id, business_id, label, label_kind, match_code, match_word, match_number, status, public_token,
       created_at, ready_at, reminded_at, acknowledged_at, expected_ready_at, phone_seen_at,
       source, pos_order_id, order_status, fulfillment, alert_at, accepted_at, cancel_reason
FROM pager_tickets
WHERE id = ? AND business_id = ?;

-- name: GetTicketByToken :one
SELECT id, business_id, label, label_kind, match_code, match_word, match_number, status, public_token,
       created_at, ready_at, reminded_at, acknowledged_at, expected_ready_at, phone_seen_at,
       source, pos_order_id, order_status, fulfillment, alert_at, accepted_at, cancel_reason
FROM pager_tickets
WHERE public_token = ?;

-- name: CountWaitingAhead :one
SELECT COUNT(*)
FROM pager_tickets
WHERE business_id = ? AND status = 'waiting' AND label_kind IS NOT NULL
  AND created_at >= sqlc.arg(open_since) AND id < ?;

-- name: LabelTicket :exec
UPDATE pager_tickets
SET label = ?, label_kind = ?, number = ?, expected_ready_at = ?
WHERE id = ? AND business_id = ? AND status = 'waiting' AND created_at >= sqlc.arg(open_since)
  AND (label_kind IS NOT NULL OR created_at >= sqlc.arg(unlabelled_since));

-- name: MarkTicketReady :exec
UPDATE pager_tickets
SET status = 'ready', ready_at = ?, reminded_at = NULL, acknowledged_at = NULL
WHERE id = ? AND business_id = ? AND status = 'waiting' AND label_kind IS NOT NULL
  AND created_at >= sqlc.arg(open_since);

-- name: RemindTicket :exec
UPDATE pager_tickets
SET reminded_at = ?, acknowledged_at = NULL
WHERE id = ? AND business_id = ? AND status = 'ready' AND created_at >= sqlc.arg(open_since);

-- name: UndoTicketReady :exec
UPDATE pager_tickets
SET status = 'waiting', ready_at = NULL, reminded_at = NULL, acknowledged_at = NULL
WHERE id = ? AND business_id = ? AND status = 'ready' AND created_at >= sqlc.arg(open_since);

-- name: CollectTicket :exec
UPDATE pager_tickets
SET status = 'collected'
WHERE id = ? AND business_id = ? AND status IN ('waiting', 'ready') AND created_at >= sqlc.arg(open_since)
  AND (label_kind IS NOT NULL OR created_at >= sqlc.arg(unlabelled_since));

-- A ticket for a POS order, labelled with the order number from the start.
-- number stays NULL: order numbers are not receipt numbers a phone could type,
-- and uk_pager_tickets_order already allows one ticket per order.
-- name: CreateOrderTicket :execresult
INSERT INTO pager_tickets (business_id, label, label_kind, status, source, public_token, phone_linked, created_at,
  expected_ready_at, pos_order_id, order_status, fulfillment, alert_at, accepted_at)
VALUES (?, ?, 'number', ?, ?, ?, FALSE, ?, ?, ?, ?, ?, ?, ?);

-- name: GetTicketByOrder :one
SELECT id, business_id, label, label_kind, match_code, match_word, match_number, status, public_token,
       created_at, ready_at, reminded_at, acknowledged_at, expected_ready_at, phone_seen_at,
       source, pos_order_id, order_status, fulfillment, alert_at, accepted_at, cancel_reason
FROM pager_tickets
WHERE business_id = ? AND pos_order_id = ?;

-- Writes an order step onto its ticket; the service has worked out every value.
-- name: SaveOrderStep :exec
UPDATE pager_tickets
SET status = ?, order_status = ?, alert_at = ?, acknowledged_at = ?, ready_at = ?, reminded_at = ?,
    accepted_at = ?, expected_ready_at = ?, cancel_reason = ?
WHERE id = ? AND business_id = ? AND pos_order_id IS NOT NULL;

-- name: SetTicketEta :exec
UPDATE pager_tickets
SET expected_ready_at = ?, alert_at = ?, acknowledged_at = NULL
WHERE id = ? AND business_id = ? AND status = 'waiting';

-- Open orders expected ready between from and to, for the kitchen's load.
-- name: CountOrdersExpectedBetween :one
SELECT COUNT(*)
FROM pager_tickets
WHERE business_id = ? AND status = 'waiting' AND pos_order_id IS NOT NULL
  AND created_at >= sqlc.arg(order_since)
  AND expected_ready_at >= sqlc.arg(from_time) AND expected_ready_at < sqlc.arg(to_time);

-- name: TouchPhoneSeen :exec
UPDATE pager_tickets
SET phone_seen_at = ?
WHERE id = ? AND business_id = ?;

-- A ticket that follows an order also rings for its earlier steps.
-- name: AcknowledgeTicket :exec
UPDATE pager_tickets
SET acknowledged_at = ?
WHERE id = ? AND business_id = ? AND acknowledged_at IS NULL
  AND (status = 'ready' OR (status = 'waiting' AND pos_order_id IS NOT NULL AND alert_at IS NOT NULL))
  AND created_at >= sqlc.arg(open_since);

-- Bounded so a venue's busiest month cannot load an unbounded number of rows.
-- name: ListLabelledTicketTimes :many
SELECT created_at, ready_at
FROM pager_tickets
WHERE business_id = ? AND label_kind IS NOT NULL AND created_at >= sqlc.arg(since)
ORDER BY id
LIMIT 50000;
