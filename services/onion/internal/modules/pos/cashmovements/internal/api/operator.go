package api

import (
	"context"
	"time"

	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/posoperator"
)

// resolveRegisterActor decides who recorded an entry, through the same gate
// every Register read uses. A queued entry is judged by when it was made and by
// how long after the PIN sign-in expired the server received it.
func (a *CashAPI) resolveRegisterActor(ctx context.Context, device *authPkg.AuthUser, businessID, locationID int64, rawToken string, occurredAt *time.Time) (posoperator.Actor, error) {
	var when time.Time
	if occurredAt != nil {
		when = *occurredAt
		// The gate reads a zero time as now. An entry that names it was made
		// before any PIN sign-in, so it is judged by a time that is as well.
		if when.IsZero() {
			when = time.Unix(0, 0)
		}
	}
	return a.Gate.Authorize(ctx, device, businessID, locationID, rawToken, when)
}
