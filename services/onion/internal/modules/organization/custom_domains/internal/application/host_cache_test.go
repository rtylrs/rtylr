package application

import (
	"context"
	"testing"

	"github.com/voxire/onion/internal/modules/organization/custom_domains/internal/domain"
	"github.com/voxire/onion/internal/platform/cache/cacher"
	cacheKeys "github.com/voxire/onion/internal/platform/cache/keys"
)

// The public menu caches which business a host belongs to. Removing,
// re-registering or verifying a domain must drop that answer at once, or a
// removed domain keeps serving its old business's menu until the entry expires.
func TestDomainChangesForgetCachedHostLookups(t *testing.T) {
	if !cacher.RedisAvailable() {
		t.Skip("needs Redis: set REDIS_ENABLED=true and REDIS_URL")
	}
	ctx := context.Background()
	hosts := cacher.Of[string]()
	cached := func(name string) bool {
		_, ok := hosts.Get(ctx, cacheKeys.PublicMenuHost(name), cacher.RemoteOnly())
		return ok
	}
	remember := func(names ...string) {
		for _, name := range names {
			hosts.Put(ctx, cacheKeys.PublicMenuHost(name), "business 41", cacher.RemoteOnly())
		}
	}
	t.Cleanup(func() { forgetHosts(ctx, "old.example.test", "new.example.test", "gone.example.test") })

	t.Run("remove", func(t *testing.T) {
		remember("gone.example.test")
		s := &Service{repo: &stubRepo{claims: []domain.CustomDomain{{BusinessID: 41, Domain: "gone.example.test", Status: domain.StatusVerified}}}}
		if err := s.Remove(ctx, 41); err != nil {
			t.Fatalf("Remove: %v", err)
		}
		if cached("gone.example.test") {
			t.Fatal("removed domain is still cached")
		}
	})

	t.Run("register a new domain", func(t *testing.T) {
		remember("old.example.test", "new.example.test")
		s := &Service{repo: &stubRepo{claims: []domain.CustomDomain{{BusinessID: 41, Domain: "old.example.test", Status: domain.StatusVerified}}}}
		if _, err := s.Register(ctx, 41, 41, "new.example.test"); err != nil {
			t.Fatalf("Register: %v", err)
		}
		if cached("old.example.test") || cached("new.example.test") {
			t.Fatal("old or new domain is still cached after registering")
		}
	})
}
