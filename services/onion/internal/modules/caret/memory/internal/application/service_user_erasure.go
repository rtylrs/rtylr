package application

import (
	"context"
	"fmt"
)

// EraseUserData deletes a deleted account's Caret conversations, reply feedback and memory. The console runs it before
// deleting the account, and running it again is harmless.
func (s *Service) EraseUserData(ctx context.Context, userID int64) error {
	if userID <= 0 {
		return fmt.Errorf("erase user data: invalid user id %d", userID)
	}
	return s.repository.EraseUserData(ctx, userID)
}
