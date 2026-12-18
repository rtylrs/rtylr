package application

import (
	"context"
	"testing"

	"github.com/voxire/onion/internal/platform/cache/cacher"
	cacheKeys "github.com/voxire/onion/internal/platform/cache/keys"
)

// A deleted business must stop serving its public menu at once, not when the
// cached bundle expires.
func TestDeleteBusiness_ClearsPublicMenuCache(t *testing.T) {
	if !cacher.RedisAvailable() {
		t.Skip("needs Redis: set REDIS_ENABLED=true and REDIS_URL")
	}
	ctx := context.Background()
	const businessID = int64(7811)
	key := cacheKeys.PublicMenuBundle(businessID, 0, "en")
	bundles := cacher.Of[string]()
	bundles.Put(ctx, key, "menu", cacher.RemoteOnly())
	t.Cleanup(func() { cacher.InvalidateScope(ctx, cacheKeys.MenuPrefix(businessID)) })

	s := &Service{repo: &mockRepo{activeOwned: 2}}
	if err := s.DeleteBusiness(ctx, businessID, 34); err != nil {
		t.Fatalf("delete business: %v", err)
	}
	if _, ok := bundles.Get(ctx, key, cacher.RemoteOnly()); ok {
		t.Fatal("deleted business still has a cached public menu")
	}
}
