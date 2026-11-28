package tenant

import (
	"context"
	"database/sql"
	"errors"
	"testing"
	"time"

	"github.com/voxire/onion/internal/platform/cache/cacher"
	cacheKeys "github.com/voxire/onion/internal/platform/cache/keys"
)

type countingScopeResolver struct {
	ownerID     int64
	businessID  int64
	ownerErr    error
	businessErr error
	ownerCalls  int
	memberCalls int
}

func (c *countingScopeResolver) ActiveBusinessOwner(context.Context, int64) (int64, error) {
	c.ownerCalls++
	return c.ownerID, c.ownerErr
}

func (c *countingScopeResolver) UserBusiness(context.Context, int64, int64) (int64, error) {
	c.memberCalls++
	return c.businessID, c.businessErr
}

func TestCachedScopeResolverCachesPositiveResultsAndInvalidatesOnScopeWipe(t *testing.T) {
	ctx := context.Background()
	if err := cacher.InitializeLocalCache(ctx); err != nil {
		t.Fatalf("InitializeLocalCache: %v", err)
	}

	stub := &countingScopeResolver{ownerID: 11, businessID: 77}
	cached := NewCachedScopeResolver(stub, time.Minute)
	t.Cleanup(func() {
		cacher.InvalidateScope(ctx, cacheKeys.BusinessPrefix(77), cacheKeys.BusinessUserPrefix(77))
	})

	owner1, err := cached.ActiveBusinessOwner(ctx, 77)
	if err != nil || owner1 != 11 {
		t.Fatalf("first ActiveBusinessOwner = (%d, %v), want (11, nil)", owner1, err)
	}
	owner2, err := cached.ActiveBusinessOwner(ctx, 77)
	if err != nil || owner2 != 11 {
		t.Fatalf("second ActiveBusinessOwner = (%d, %v), want (11, nil)", owner2, err)
	}
	if stub.ownerCalls != 1 {
		t.Fatalf("ownerCalls = %d, want 1", stub.ownerCalls)
	}

	biz1, err := cached.UserBusiness(ctx, 77, 99)
	if err != nil || biz1 != 77 {
		t.Fatalf("first UserBusiness = (%d, %v), want (77, nil)", biz1, err)
	}
	biz2, err := cached.UserBusiness(ctx, 77, 99)
	if err != nil || biz2 != 77 {
		t.Fatalf("second UserBusiness = (%d, %v), want (77, nil)", biz2, err)
	}
	if stub.memberCalls != 1 {
		t.Fatalf("memberCalls = %d, want 1", stub.memberCalls)
	}

	// Revoking the user's cache scope immediately evicts cached membership.
	cacher.InvalidateScope(ctx, cacheKeys.UserPrefix(99))
	stub.businessID = 0
	stub.businessErr = sql.ErrNoRows
	if _, err := cached.UserBusiness(ctx, 77, 99); !errors.Is(err, sql.ErrNoRows) {
		t.Fatalf("revoked UserBusiness err = %v, want sql.ErrNoRows", err)
	}
	if stub.memberCalls != 2 {
		t.Fatalf("memberCalls after user invalidation = %d, want 2", stub.memberCalls)
	}

	// Deactivating the business immediately evicts cached active-owner lookup.
	cacher.InvalidateScope(ctx, cacheKeys.BusinessPrefix(77), cacheKeys.BusinessUserPrefix(77))
	stub.ownerID = 0
	stub.ownerErr = sql.ErrNoRows
	if _, err := cached.ActiveBusinessOwner(ctx, 77); !errors.Is(err, sql.ErrNoRows) {
		t.Fatalf("deactivated ActiveBusinessOwner err = %v, want sql.ErrNoRows", err)
	}
	if stub.ownerCalls != 2 {
		t.Fatalf("ownerCalls after business invalidation = %d, want 2", stub.ownerCalls)
	}
}

func TestCachedScopeResolverNeverCachesErrorsOrDefaultBusiness(t *testing.T) {
	ctx := context.Background()
	if err := cacher.InitializeLocalCache(ctx); err != nil {
		t.Fatalf("InitializeLocalCache: %v", err)
	}

	stub := &countingScopeResolver{ownerErr: errors.New("db error"), businessID: 77}
	cached := NewCachedScopeResolver(stub, time.Minute)

	if _, err := cached.ActiveBusinessOwner(ctx, 88); err == nil {
		t.Fatal("expected first ActiveBusinessOwner error")
	}
	if _, err := cached.ActiveBusinessOwner(ctx, 88); err == nil {
		t.Fatal("expected second ActiveBusinessOwner error")
	}
	if stub.ownerCalls != 2 {
		t.Fatalf("ownerCalls on error = %d, want 2 (errors must not be cached)", stub.ownerCalls)
	}

	// businessID == 0 (default business fallback) must stay uncached.
	if _, err := cached.UserBusiness(ctx, 0, 55); err != nil {
		t.Fatalf("first default UserBusiness: %v", err)
	}
	if _, err := cached.UserBusiness(ctx, 0, 55); err != nil {
		t.Fatalf("second default UserBusiness: %v", err)
	}
	if stub.memberCalls != 2 {
		t.Fatalf("memberCalls for default business = %d, want 2", stub.memberCalls)
	}
}
