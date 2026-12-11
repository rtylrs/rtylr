package scopes

import (
	"context"
	"time"

	"github.com/voxire/onion/internal/platform/cache/cacher"
	cacheKeys "github.com/voxire/onion/internal/platform/cache/keys"
	"github.com/voxire/onion/internal/platform/tenant"
)

// cachedScopeResolver is this module's adapter for the tenant.ScopeResolver
// port. Business lookups and their caching belong to the module that owns the
// business tables; the platform only sees the port.
type cachedScopeResolver struct {
	inner tenant.ScopeResolver
	ttl   time.Duration
}

// NewCachedReader caches positive active-business and member-scope
// lookups for ttl so hot API requests do not repeat identical MySQL checks.
// Negative/error results and default-business (businessID == 0) lookups are
// never cached so revocations and failures remain fail-closed.
// Entries live in Redis only. Invalidation clears Redis and the invalidating
// pod's memory, so a per-pod copy would let a removed member keep resolving
// on other pods.
func NewCachedReader(inner tenant.ScopeResolver, ttl time.Duration) tenant.ScopeResolver {
	if inner == nil || ttl <= 0 {
		return inner
	}
	return &cachedScopeResolver{inner: inner, ttl: ttl}
}

func (r *cachedScopeResolver) ActiveBusinessOwner(ctx context.Context, businessID int64) (int64, error) {
	if businessID <= 0 {
		return r.inner.ActiveBusinessOwner(ctx, businessID)
	}

	key := cacheKeys.BusinessActiveOwner(businessID)
	cache := cacher.Of[int64]()
	if ownerID, ok := cache.Get(ctx, key, cacher.RemoteOnly()); ok && ownerID > 0 {
		return ownerID, nil
	}

	ownerID, err := r.inner.ActiveBusinessOwner(ctx, businessID)
	if err != nil || ownerID <= 0 {
		return ownerID, err
	}

	cache.Put(ctx, key, ownerID, cacher.RemoteOnly(), cacher.WithExpiry(ctx, r.ttl))
	return ownerID, nil
}

func (r *cachedScopeResolver) UserBusiness(ctx context.Context, businessID, userID int64) (int64, error) {
	if businessID <= 0 || userID <= 0 {
		return r.inner.UserBusiness(ctx, businessID, userID)
	}

	key := cacheKeys.UserBusinessScope(userID, businessID)
	cache := cacher.Of[int64]()
	if resolved, ok := cache.Get(ctx, key, cacher.RemoteOnly()); ok && resolved > 0 {
		return resolved, nil
	}

	resolved, err := r.inner.UserBusiness(ctx, businessID, userID)
	if err != nil || resolved <= 0 {
		return resolved, err
	}

	cache.Put(ctx, key, resolved, cacher.RemoteOnly(), cacher.WithExpiry(ctx, r.ttl))
	return resolved, nil
}
