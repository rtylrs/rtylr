package auth

import (
	"context"
	"time"

	"github.com/voxire/onion/internal/platform/authorization"
)

type ContextKey string

const (
	AuthUserKey ContextKey = "auth_user"
)

//nolint:revive // stutter is preferred over changing struct name across hundreds of files
type AuthUser struct {
	UserID             int64                             `json:"user_id"`
	BusinessID         int64                             `json:"business_id"`
	SessionID          int64                             `json:"session_id,omitempty"`
	IsConsoleAdmin     bool                              `json:"is_console_admin,omitempty"`
	Platform           string                            `json:"platform,omitempty"`
	PlatformUserID     int64                             `json:"platform_user_id,omitempty"`
	PlanID             int64                             `json:"plan_id,omitempty"`
	Token              string                            `json:"token"`
	IP                 string                            `json:"ip"`
	EffectiveAccess    *authorization.EffectiveAccess    `json:"effective_access,omitempty"`
	ProvisioningStatus *authorization.ProvisioningStatus `json:"provisioning_status,omitempty"`
	OAuthClientID      string                            `json:"oauth_client_id,omitempty"`
	OAuthScopes        []string                          `json:"oauth_scopes,omitempty"`
}

// EffectiveAccessResolver supplies server-resolved tenant authorization for
// a request. Implementations must fail closed when normalized data is invalid.
type EffectiveAccessResolver interface {
	GetEffectiveAccess(ctx context.Context, businessID, userID int64) (*authorization.EffectiveAccess, error)
}

type ProvisioningStatusResolver interface {
	GetProvisioningStatus(ctx context.Context, userID int64) (*authorization.ProvisioningStatus, error)
}

type BusinessProvisioningStatusResolver interface {
	GetProvisioningStatusForBusiness(ctx context.Context, businessID, userID int64) (*authorization.ProvisioningStatus, error)
}

type MFAVerifiedResolver interface {
	IsMFAVerified(ctx context.Context, userID int64) (bool, error)
}

type BusinessMFAVerifiedResolver interface {
	IsMFAVerifiedForBusiness(ctx context.Context, businessID, userID int64) (bool, error)
}

type ProvisioningStateStore interface {
	ProvisioningStatusResolver
	MarkPasswordChanged(ctx context.Context, userID int64) error
}

type TokenClaims struct {
	UserID         int64
	BusinessID     int64
	SessionID      int64
	IsConsoleAdmin bool
	Platform       string
	PlatformUserID int64
	PlanID         int64
	OAuthClientID  string
	Scope          string
	ExpiresAt      time.Time
}

type TokenValidator interface {
	ValidateToken(ctx context.Context, token string) (int64, error)
	ValidateTokenFull(ctx context.Context, token string) (*TokenClaims, error)
}

func GetAuthUser(ctx context.Context) (*AuthUser, bool) {
	value := ctx.Value(AuthUserKey)
	if value == nil {
		return nil, false
	}

	authUser, ok := value.(*AuthUser)

	return authUser, ok
}
