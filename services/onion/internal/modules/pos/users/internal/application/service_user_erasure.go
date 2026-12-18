package application

import (
	"context"
	"fmt"
)

// EraseUserData deactivates a deleted account's POS roster rows in every business. The console runs it before
// deleting the account, and running it again is harmless.
func (s *Service) EraseUserData(ctx context.Context, userID int64) error {
	if userID <= 0 {
		return fmt.Errorf("erase user data: invalid user id %d", userID)
	}
	return s.repo.EraseUserData(ctx, userID)
}
