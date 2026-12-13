package api

import (
	"context"
	"time"

	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/posoperator"
)

// resolveRegisterActor decides who recorded an entry, through the same gate
// every Register read uses. A queued entry is judged by when it was made.
func (a *CashAPI) resolveRegisterActor(ctx context.Context, device *authPkg.AuthUser, businessID, locationID int64, rawToken string, occurredAt *time.Time) (posoperator.Actor, error) {
	var when time.Time
	if occurredAt != nil {
		when = *occurredAt
	}
	return a.Gate.Authorize(ctx, device, businessID, locationID, rawToken, when)
}
