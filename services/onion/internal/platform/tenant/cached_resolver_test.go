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

// Invalidation clears Redis and the invalidating pod's memory only. A copy in
// this pod's memory would survive a revocation made on another pod, so the
// resolver must keep none, sharing one copy through Redis when there is one.
func TestCachedScopeResolverKeepsNoPerPodCopy(t *testing.T) {
	ctx := context.Background()
	if err := cacher.InitializeLocalCache(ctx); err != nil {
		t.Fatalf("InitializeLocalCache: %v", err)
	}

	stub := &countingScopeResolver{ownerID: 11, businessID: 77}
	cached := NewCachedScopeResolver(stub, time.Minute)
	t.Cleanup(func() {
		cacher.InvalidateScope(ctx, cacheKeys.BusinessPrefix(77), cacheKeys.BusinessUserPrefix(77))
	})

	for i := 0; i < 2; i++ {
		if owner, err := cached.ActiveBusinessOwner(ctx, 77); err != nil || owner != 11 {
			t.Fatalf("ActiveBusinessOwner = (%d, %v), want (11, nil)", owner, err)
		}
		if biz, err := cached.UserBusiness(ctx, 77, 99); err != nil || biz != 77 {
			t.Fatalf("UserBusiness = (%d, %v), want (77, nil)", biz, err)
		}
	}

	memory := cacher.Of[int64]()
	if _, ok := memory.Get(ctx, cacheKeys.BusinessActiveOwner(77), cacher.MemoryOnly()); ok {
		t.Fatal("active owner was kept in this pod's memory")
	}
	if _, ok := memory.Get(ctx, cacheKeys.UserBusinessScope(99, 77), cacher.MemoryOnly()); ok {
		t.Fatal("member scope was kept in this pod's memory")
	}
	// The repeat is served by Redis when there is one, never by this pod.
	want := 2
	if cacher.RedisAvailable() {
		want = 1
	}
	if stub.ownerCalls != want || stub.memberCalls != want {
		t.Fatalf("calls = (%d, %d), want (%d, %d)", stub.ownerCalls, stub.memberCalls, want, want)
	}

	// A revoked membership is seen on the very next request after the
	// revocation clears the scope, as the membership change does.
	cacher.InvalidateScope(ctx, cacheKeys.BusinessUserPrefix(77))
	stub.businessID = 0
	stub.businessErr = sql.ErrNoRows
	if _, err := cached.UserBusiness(ctx, 77, 99); !errors.Is(err, sql.ErrNoRows) {
		t.Fatalf("revoked UserBusiness err = %v, want sql.ErrNoRows", err)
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
