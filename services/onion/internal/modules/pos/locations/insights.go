package locations

import (
	"context"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
)

func (m *Module) InsightsLocationExists(ctx context.Context, businessID, locationID int64) (bool, error) {
	return m.repository.InsightsLocationExists(ctx, businessID, locationID)
}

func (m *Module) InsightsListLocations(ctx context.Context, businessID int64, limit, offset int32) ([]poscontract.RegisterLocation, int64, error) {
	return m.repository.InsightsListLocations(ctx, businessID, limit, offset)
}
