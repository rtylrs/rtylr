-- A deleted account keeps no POS location access in any business.
-- name: DeleteMemberLocationsForErasedUser :exec
DELETE FROM pos_member_locations WHERE user_id = ?;
