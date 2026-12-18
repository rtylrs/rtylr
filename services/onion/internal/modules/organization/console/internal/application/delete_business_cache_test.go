package application

import (
	"context"
	"testing"

	"github.com/voxire/onion/internal/platform/cache/cacher"
	cacheKeys "github.com/voxire/onion/internal/platform/cache/keys"
)

// deleteOnlyRepo implements the one repository call DeleteBusiness makes; any
// other call panics on the nil embedded interface, which fails the test.
type deleteOnlyRepo struct {
	repository
	deleted int64
}

func (r *deleteOnlyRepo) DeleteBusiness(_ context.Context, id int64) error {
	r.deleted = id
	return nil
}

// Deleting a business from the console must stop it resolving and stop its
// public menu at once, not when the cached owner, member scope and bundle expire.
func TestConsoleDeleteBusinessClearsBusinessCaches(t *testing.T) {
	if !cacher.RedisAvailable() {
		t.Skip("needs Redis: set REDIS_ENABLED=true and REDIS_URL")
	}
	ctx := context.Background()
	const businessID, userID = int64(7821), int64(7822)
	ids := cacher.Of[int64]()
	keys := []string{
		cacheKeys.BusinessActiveOwner(businessID),
		cacheKeys.UserBusinessScope(userID, businessID),
		cacheKeys.PublicMenuBundle(businessID, 0, "en"),
	}
	for _, key := range keys {
		ids.Put(ctx, key, businessID, cacher.RemoteOnly())
	}
	t.Cleanup(func() {
		cacher.InvalidateScope(ctx, cacheKeys.BusinessPrefix(businessID), cacheKeys.BusinessUserPrefix(businessID), cacheKeys.MenuPrefix(businessID))
	})

	repo := &deleteOnlyRepo{}
	if err := (&Service{repo: repo}).DeleteBusiness(ctx, businessID); err != nil {
		t.Fatalf("DeleteBusiness: %v", err)
	}
	if repo.deleted != businessID {
		t.Fatalf("deleted = %d, want %d", repo.deleted, businessID)
	}
	for _, key := range keys {
		if _, ok := ids.Get(ctx, key, cacher.RemoteOnly()); ok {
			t.Errorf("%s is still cached after the business was deleted", key)
		}
	}
}
