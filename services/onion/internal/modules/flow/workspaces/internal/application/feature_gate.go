package application

import "context"

// FeatureGate reports whether a feature flag is on for a user of a business
// (userID 0 for work no user started, such as webhooks).
type FeatureGate func(ctx context.Context, key string, businessID, userID int64) bool

// SetFeatureGate wires the platform's feature flags. Without one, every
// feature is on: tests and tools build the service without the flag store,
// while the API wires it so unlaunched features stay off.
func (s *Service) SetFeatureGate(gate FeatureGate) { s.featureGate = gate }

func (s *Service) featureOn(ctx context.Context, key string, businessID, userID int64) bool {
	return s.featureGate == nil || s.featureGate(ctx, key, businessID, userID)
}

// FeatureOn is featureOn for the API layer, which turns a switched-off
// feature's endpoints into 404s.
func (s *Service) FeatureOn(ctx context.Context, key string, businessID, userID int64) bool {
	return s.featureOn(ctx, key, businessID, userID)
}
