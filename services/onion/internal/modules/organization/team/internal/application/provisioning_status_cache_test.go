package application

import (
	"context"
	"testing"

	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/cache/cacher"
	cacheKeys "github.com/voxire/onion/internal/platform/cache/keys"
)

// The provisioning status carries membership state. Invalidation reaches Redis
// and the invalidating pod only, so the status must never sit in a pod's memory
// where a revocation made elsewhere cannot clear it.
func TestProvisioningStatusIsNeverKeptInPodMemory(t *testing.T) {
	ctx := context.Background()
	if err := cacher.InitializeLocalCache(ctx); err != nil {
		t.Fatalf("InitializeLocalCache: %v", err)
	}
	const businessID, userID = int64(7701), int64(7702)
	key := cacheKeys.UserProvisioningStatus(userID, businessID)
	t.Cleanup(func() { cacher.InvalidateScope(ctx, cacheKeys.UserPrefix(userID)) })

	loads := 0
	load := func(context.Context) (*authorization.ProvisioningStatus, bool, error) {
		loads++
		return &authorization.ProvisioningStatus{State: authorization.ProvisioningActive}, true, nil
	}
	s := &Service{}
	for i := 0; i < 2; i++ {
		if status, err := s.cachedProvisioningStatus(ctx, businessID, userID, load); err != nil || status == nil {
			t.Fatalf("cachedProvisioningStatus = (%v, %v)", status, err)
		}
	}

	if _, ok := cacher.Of[authorization.ProvisioningStatus]().Get(ctx, key, cacher.MemoryOnly()); ok {
		t.Fatal("provisioning status was kept in this pod's memory")
	}
	// The repeat is served by Redis when there is one, never by this pod.
	want := 2
	if cacher.RedisAvailable() {
		want = 1
	}
	if loads != want {
		t.Fatalf("loads = %d, want %d", loads, want)
	}
}
