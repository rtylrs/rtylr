package featuresupport

import (
	"context"
	"database/sql"
	"fmt"
	"net/http"

	moduleinfra "github.com/voxire/onion/internal/modules/organization/featuresupport/internal/infrastructure"

	"github.com/voxire/onion/internal/modules/organization/featuresupport/internal/api"
	"github.com/voxire/onion/internal/modules/organization/featuresupport/internal/application"
	hubfeaturev1 "github.com/voxire/voxie/gen/go/hub/feature/v1"
)

type Module struct {
	service *application.Service
}

func NewModule(ctx context.Context, db *sql.DB) *Module {
	return &Module{service: application.NewService(ctx, moduleinfra.NewRepository(db))}
}

func (m *Module) RegisterAPI(mux *http.ServeMux) {
	if err := hubfeaturev1.RegisterFeatureServiceServer(
		api.NewFeatureAPI(m.service),
		hubfeaturev1.WithMux(mux),
	); err != nil {
		panic(fmt.Errorf("register hub feature service: %w", err))
	}
}

// IsFlagEnabled reports whether a global super-admin feature flag is active.
func (m *Module) IsFlagEnabled(ctx context.Context, key string, defaultVal bool) bool {
	return m.service.IsFlagEnabled(ctx, key, defaultVal)
}

// IsEnabledFor reports whether a feature flag is on for one user of one
// business (userID 0 when there is none), so modules can gate their API and
// background work on the same flags the portal resolves.
func (m *Module) IsEnabledFor(ctx context.Context, key string, businessID, userID int64, defaultVal bool) bool {
	return m.service.IsEnabledFor(ctx, key, businessID, userID, defaultVal)
}

// EnabledFor is IsEnabledFor for work that must not run on a guess: a failed
// lookup is returned as an error instead of a default, so the caller can
// refuse and be retried.
func (m *Module) EnabledFor(ctx context.Context, key string, businessID, userID int64) (bool, error) {
	return m.service.EnabledFor(ctx, key, businessID, userID)
}

// GetAnonymousRoutes exposes anonymous feature resolution without auth. The
// per-user and admin surfaces remain protected.
func (m *Module) GetAnonymousRoutes() []string {
	return []string{"/hub/feature/v1/features"}
}
