package infrastructure

import (
	"context"
	"database/sql"
)

// EraseUserData unlinks a deleted account from its employee records in every
// business. The records stay for HR history. Running it again changes nothing.
func (r *Repository) EraseUserData(ctx context.Context, userID int64) error {
	return r.queries.UnlinkEmployeesFromErasedUser(ctx, sql.NullInt64{Int64: userID, Valid: true})
}
