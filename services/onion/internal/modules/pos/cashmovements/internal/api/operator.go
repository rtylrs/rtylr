package api

import (
	"context"
	"net/http"
	"strings"
	"time"

	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/platform/posoperator"
)

// parseOccurredAt reads when an entry was made; empty means the client did not
// say. The zero time is refused: the database cannot store it, and the gate
// reads it as now.
func parseOccurredAt(raw string) (*time.Time, error) {
	raw = strings.TrimSpace(raw)
	if raw == "" {
		return nil, nil
	}
	parsed, err := time.Parse(time.RFC3339, raw)
	if err != nil {
		return nil, onekiterrors.New(http.StatusBadRequest, "occurred_at must be an RFC 3339 time")
	}
	if !parsed.After(time.Time{}) {
		return nil, onekiterrors.New(http.StatusBadRequest, "occurred_at must be when the entry was made")
	}
	return &parsed, nil
}

// resolveRegisterActor decides who recorded an entry, through the same gate
// every Register read uses. A queued entry is judged by when it was made and by
// how long after the PIN sign-in expired the server received it.
func (a *CashAPI) resolveRegisterActor(ctx context.Context, device *authPkg.AuthUser, businessID, locationID int64, rawToken string, occurredAt *time.Time) (posoperator.Actor, error) {
	var when time.Time
	if occurredAt != nil {
		when = *occurredAt
	}
	return a.Gate.Authorize(ctx, device, businessID, locationID, rawToken, when)
}
