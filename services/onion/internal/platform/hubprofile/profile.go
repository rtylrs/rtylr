package hubprofile

import (
	"context"
	"errors"

	"github.com/voxire/onion/internal/platform/authorization"
)

var (
	ErrUserNotFound = errors.New("user not found")
	// ErrNotInBusiness is an account that is not an active member of the
	// business, which includes someone who has not accepted an invitation yet.
	ErrNotInBusiness = errors.New("not a member of this business")
)

type Profile struct {
	ID                 int64
	Email              string
	FullName           string
	BusinessID         int64
	BusinessName       string
	IsConsoleAdmin     bool
	Onboarded          bool
	EffectiveAccess    *authorization.EffectiveAccess
	ProvisioningStatus *authorization.ProvisioningStatus
}

type Resolver interface {
	GetProfile(ctx context.Context, userID, businessID int64) (Profile, error)
}
