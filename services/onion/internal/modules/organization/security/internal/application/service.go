package application

import (
	"context"
	"errors"
	"fmt"
	"time"

	"github.com/voxire/onion/internal/modules/organization/security/internal/domain"
	"github.com/voxire/onion/internal/platform/cache/cacher"
	cacheKeys "github.com/voxire/onion/internal/platform/cache/keys"
)

// Security data is per-user; everything lives under cacheKeys.UserPrefix so
// the public /invalidate-cache?type=user&id=X path wipes it for free.
const securityTTL = 5 * time.Minute

var ErrMFAEnforcedByOrganization = domain.ErrMFAEnforcedByOrganization

const (
	defaultLoginHistoryPageSize int64 = 20
	maxLoginHistoryPageSize     int64 = 100
)

type Service struct {
	repo repository
}

// repository is the persistence surface the service depends on. The step-up
// gate in front of every second-factor mutation has to be exercisable without
// a database, so the concrete infrastructure type is held behind this
// interface rather than as a struct field.
type repository interface {
	GetSecuritySettings(ctx context.Context, userID int64) (domain.SecuritySettings, error)
	SetTwoFactor(ctx context.Context, userID int64, enabled bool) error
	GetLoginHistory(ctx context.Context, userID int64, limit, offset int) ([]domain.LoginEntry, int64, error)
	InvalidateAllSessions(ctx context.Context, userID int64) error
	RecordLogin(ctx context.Context, userID int64, email, method, ip, userAgent string, success bool) error
	BeginMFAEnrollment(ctx context.Context, userID int64, encryptedSecret []byte) error
	GetMFASecret(ctx context.Context, userID int64, active bool) ([]byte, error)
	CompleteMFAEnrollment(ctx context.Context, userID int64, recoveryHashes [][]byte) error
	MarkMFAVerified(ctx context.Context, userID int64) error
	// ConsumeTOTPCounter records counter as used and reports false when that
	// time step, or a later one, was already accepted for the active factor.
	ConsumeTOTPCounter(ctx context.Context, userID, counter int64) (bool, error)
	GetMFAFactorState(ctx context.Context, userID int64) (domain.MFAFactorState, error)
	ListRecoveryCodes(ctx context.Context, userID int64) ([]domain.RecoveryCodeRow, error)
	ConsumeRecoveryCode(ctx context.Context, userID, id int64) error
	GetOrganizationMFAEnforced(ctx context.Context, businessID int64) (bool, error)
	SetOrganizationMFAEnforced(ctx context.Context, businessID int64, enforced bool) error
}

func NewService(_ context.Context, repo repository) *Service {
	return &Service{
		repo: repo,
	}
}

func invalidateSecurityScope(ctx context.Context, userID int64) {
	cacher.InvalidateScope(ctx, cacheKeys.UserPrefix(userID))
}

func (s *Service) GetSettings(ctx context.Context, userID int64) (domain.SecuritySettings, error) {
	key := cacheKeys.Scoped("user", userID, "security_settings")
	return cacher.Of[domain.SecuritySettings]().GetOrComputeSingle(ctx, key,
		func(ctx context.Context) (domain.SecuritySettings, error) {
			return s.repo.GetSecuritySettings(ctx, userID)
		},
		cacher.WithExpiry(ctx, securityTTL),
	)
}

func (s *Service) SetTwoFactor(ctx context.Context, userID int64, enabled bool) error {
	if err := s.requireStepUp(ctx, userID); err != nil {
		return err
	}
	if err := s.repo.SetTwoFactor(ctx, userID, enabled); err != nil {
		return err
	}
	invalidateSecurityScope(ctx, userID)
	return nil
}

func (s *Service) GetOrganizationMFAEnforced(ctx context.Context, businessID int64) (bool, error) {
	return s.repo.GetOrganizationMFAEnforced(ctx, businessID)
}

func (s *Service) SetOrganizationMFAEnforced(ctx context.Context, businessID int64, enforced bool) error {
	if err := s.repo.SetOrganizationMFAEnforced(ctx, businessID, enforced); err != nil {
		return err
	}
	cacher.InvalidateScope(ctx, cacheKeys.BusinessUserPrefix(businessID))
	return nil
}

func IsMFAEnforcedByOrganization(err error) bool {
	return errors.Is(err, ErrMFAEnforcedByOrganization)
}

type loginHistoryPage struct {
	Entries []domain.LoginEntry
	Total   int64
	HasMore bool
}

// NormalizeLoginHistoryPagination applies the public defaults and upper bound
// used by both the API and the cached repository query.
func NormalizeLoginHistoryPagination(page, pageSize int64) (int64, int64) {
	if page < 1 {
		page = 1
	}
	if pageSize < 1 {
		pageSize = defaultLoginHistoryPageSize
	}
	if pageSize > maxLoginHistoryPageSize {
		pageSize = maxLoginHistoryPageSize
	}
	return page, pageSize
}

func (s *Service) GetLoginHistory(ctx context.Context, userID, page, pageSize int64) ([]domain.LoginEntry, int64, bool, error) {
	page, pageSize = NormalizeLoginHistoryPagination(page, pageSize)
	key := cacheKeys.Scoped("user", userID, fmt.Sprintf("login_history|p=%d|ps=%d", page, pageSize))
	result, err := cacher.Of[loginHistoryPage]().GetOrComputeSingle(ctx, key,
		func(ctx context.Context) (loginHistoryPage, error) {
			entries, total, err := s.repo.GetLoginHistory(
				ctx,
				userID,
				int(pageSize+1),
				int((page-1)*pageSize),
			)
			if err != nil {
				return loginHistoryPage{}, err
			}

			hasMore := len(entries) > int(pageSize)
			if hasMore {
				entries = entries[:pageSize]
			}
			return loginHistoryPage{Entries: entries, Total: total, HasMore: hasMore}, nil
		},
		cacher.WithExpiry(ctx, 1*time.Minute),
	)
	return result.Entries, result.Total, result.HasMore, err
}

func (s *Service) InvalidateAllSessions(ctx context.Context, userID int64) error {
	// Revoking every session is a credential-adjacent mutation: it is also the
	// cheapest way for a stolen token to lock the legitimate user out, so it
	// sits behind the same step-up as the factor itself.
	if err := s.requireStepUp(ctx, userID); err != nil {
		return err
	}
	if err := s.repo.InvalidateAllSessions(ctx, userID); err != nil {
		return err
	}
	invalidateSecurityScope(ctx, userID)
	return nil
}

// RecordLogin stores a login event in the history table; invalidates the
// per-user login_history cache so the next GET is fresh.
func (s *Service) RecordLogin(ctx context.Context, userID int64, email, method, ip, userAgent string, success bool) {
	_ = s.repo.RecordLogin(ctx, userID, email, method, ip, userAgent, success)
	invalidateSecurityScope(ctx, userID)
}
