package application

import (
	"context"
	"crypto/rand"
	"crypto/subtle"
	"encoding/hex"
	"errors"
	"fmt"
	"net"
	"strings"

	"github.com/voxire/onion/internal/modules/organization/custom_domains/internal/domain"
	"github.com/voxire/onion/internal/platform/cache/cacher"
	cacheKeys "github.com/voxire/onion/internal/platform/cache/keys"
)

// forgetHosts drops cached public menu host lookups, so a domain that moved,
// was verified or was removed stops resolving to its old answer at once.
func forgetHosts(ctx context.Context, domainNames ...string) {
	for _, name := range domainNames {
		if name != "" {
			cacher.InvalidateScope(ctx, cacheKeys.PublicMenuHost(name))
		}
	}
}

type txtResolver interface {
	LookupTXT(context.Context, string) ([]string, error)
}

type Service struct {
	repo     repository
	resolver txtResolver
}

func NewService(_ context.Context, repo repository) *Service {
	return &Service{repo: repo, resolver: net.DefaultResolver}
}

func (s *Service) Get(ctx context.Context, businessID int64) (domain.CustomDomain, error) {
	return s.repo.Get(ctx, businessID)
}

func (s *Service) ResolveVerifiedBusinessID(ctx context.Context, domainName string) (int64, bool, error) {
	normalized := strings.TrimSuffix(strings.ToLower(strings.TrimSpace(domainName)), ".")
	if normalized == "" {
		return 0, false, nil
	}
	item, err := s.repo.GetVerifiedByDomain(ctx, normalized)
	if errors.Is(err, domain.ErrNotFound) {
		return 0, false, nil
	}
	if err != nil {
		return 0, false, err
	}
	return item.BusinessID, true, nil
}

// Register records a pending claim. Only a verified claim by another business
// blocks it: an unverified claim proves nothing, so it must not let someone
// squat a domain they do not control.
func (s *Service) Register(ctx context.Context, ownerID, businessID int64, rawDomain string) (domain.CustomDomain, error) {
	domainName := strings.TrimSuffix(strings.ToLower(strings.TrimSpace(rawDomain)), ".")
	if err := validateDomain(domainName); err != nil {
		return domain.CustomDomain{}, err
	}
	if holder, err := s.repo.GetVerifiedByDomain(ctx, domainName); err == nil && holder.BusinessID != businessID {
		return domain.CustomDomain{}, domain.ErrConflict
	} else if err != nil && !errors.Is(err, domain.ErrNotFound) {
		return domain.CustomDomain{}, err
	}
	previousDomain := ""
	if current, err := s.repo.Get(ctx, businessID); err == nil {
		if current.Domain == domainName && current.Status == domain.StatusVerified {
			return current, nil
		}
		previousDomain = current.Domain
	} else if !errors.Is(err, domain.ErrNotFound) {
		return domain.CustomDomain{}, err
	}
	tokenBytes := make([]byte, 24)
	if _, err := rand.Read(tokenBytes); err != nil {
		return domain.CustomDomain{}, err
	}
	registered, err := s.repo.Register(ctx, domain.CustomDomain{OwnerID: ownerID, BusinessID: businessID, Domain: domainName, VerificationToken: hex.EncodeToString(tokenBytes)})
	if err != nil {
		return domain.CustomDomain{}, err
	}
	forgetHosts(ctx, previousDomain, domainName)
	return registered, nil
}

func (s *Service) Verify(ctx context.Context, businessID int64, token string) (domain.CustomDomain, error) {
	current, err := s.repo.Get(ctx, businessID)
	if err != nil {
		return domain.CustomDomain{}, err
	}
	trimmedToken := strings.TrimSpace(token)
	if trimmedToken == "" || subtle.ConstantTimeCompare([]byte(trimmedToken), []byte(current.VerificationToken)) != 1 {
		return domain.CustomDomain{}, domain.ErrInvalidToken
	}
	if current.Status == domain.StatusVerified {
		return current, nil
	}
	if holder, err := s.repo.GetVerifiedByDomain(ctx, current.Domain); err == nil && holder.BusinessID != businessID {
		return domain.CustomDomain{}, domain.ErrConflict
	} else if err != nil && !errors.Is(err, domain.ErrNotFound) {
		return domain.CustomDomain{}, err
	}
	if !s.dnsChallengeMatches(ctx, current.Domain, current.VerificationToken) {
		return domain.CustomDomain{}, domain.ErrDNSVerificationFailed
	}
	if err := s.repo.Verify(ctx, businessID, current.VerificationToken); err != nil {
		return domain.CustomDomain{}, err
	}
	forgetHosts(ctx, current.Domain)
	return s.repo.Get(ctx, businessID)
}

func (s *Service) Remove(ctx context.Context, businessID int64) error {
	current, err := s.repo.Get(ctx, businessID)
	if err != nil && !errors.Is(err, domain.ErrNotFound) {
		return err
	}
	if err := s.repo.Remove(ctx, businessID); err != nil {
		return err
	}
	forgetHosts(ctx, current.Domain)
	return nil
}

func validateDomain(value string) error {
	if value == "" || len(value) > 253 || net.ParseIP(value) != nil {
		return fmt.Errorf("invalid custom domain")
	}
	blockedSuffixes := []string{"rtylr.com", "tryrtylr.com", "voxire.com", "voxire.dev"}
	for _, suffix := range blockedSuffixes {
		if value == suffix || strings.HasSuffix(value, "."+suffix) {
			return fmt.Errorf("invalid custom domain")
		}
	}
	labels := strings.Split(value, ".")
	if len(labels) < 2 {
		return fmt.Errorf("invalid custom domain")
	}
	for _, label := range labels {
		if len(label) == 0 || len(label) > 63 || label[0] == '-' || label[len(label)-1] == '-' {
			return fmt.Errorf("invalid custom domain")
		}
		for _, char := range label {
			if (char < 'a' || char > 'z') && (char < '0' || char > '9') && char != '-' {
				return fmt.Errorf("invalid custom domain")
			}
		}
	}
	return nil
}

func (s *Service) dnsChallengeMatches(ctx context.Context, domainName, token string) bool {
	if s.resolver == nil {
		return false
	}
	records, err := s.resolver.LookupTXT(ctx, "_rtylr-challenge."+domainName)
	if err != nil {
		return false
	}
	for _, record := range records {
		record = strings.Trim(strings.TrimSpace(record), `"`)
		if subtle.ConstantTimeCompare([]byte(record), []byte(token)) == 1 {
			return true
		}
	}
	return false
}

type repository interface {
	Get(ctx context.Context, businessID int64) (domain.CustomDomain, error)
	GetVerifiedByDomain(ctx context.Context, domainName string) (domain.CustomDomain, error)
	Register(ctx context.Context, input domain.CustomDomain) (domain.CustomDomain, error)
	Remove(ctx context.Context, businessID int64) error
	Verify(ctx context.Context, businessID int64, token string) error
}
