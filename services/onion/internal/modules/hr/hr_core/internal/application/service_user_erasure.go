package application

import (
	"context"
	"fmt"
)

// EraseUserData unlinks a deleted account from its employee records in every business and keeps the records. The console runs it before
// deleting the account, and running it again is harmless.
func (s *Service) EraseUserData(ctx context.Context, userID int64) error {
	if userID <= 0 {
		return fmt.Errorf("erase user data: invalid user id %d", userID)
	}
	return s.repo.EraseUserData(ctx, userID)
}
