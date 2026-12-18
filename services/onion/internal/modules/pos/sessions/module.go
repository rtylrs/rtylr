package sessions

import (
	"context"
	"database/sql"
	"fmt"
	"net/http"

	moduleinfra "github.com/voxire/onion/internal/modules/pos/sessions/internal/infrastructure"

	"github.com/voxire/onion/internal/modules/pos/sessions/internal/api"
	"github.com/voxire/onion/internal/modules/pos/sessions/internal/application"
	"github.com/voxire/onion/internal/platform/poshistory"
	possessionv1 "github.com/voxire/voxie/gen/go/pos/session/v1"
)

type Module struct {
	service *application.Service
}

// NewModule takes the business base currency from Organization, which owns it:
// a session whose location has no currency counts its cash in that one.
func NewModule(ctx context.Context, db *sql.DB, baseCurrency func(context.Context, int64) (string, error)) *Module {
	return &Module{service: application.NewService(ctx, moduleinfra.NewRepository(db, baseCurrency))}
}

// WithHistory records each currency of every register close in the POS
// History. Without it a close is refused.
func (m *Module) WithHistory(history poshistory.Recorder) *Module {
	m.service.WithHistory(history)
	return m
}

func (m *Module) RegisterAPI(mux *http.ServeMux) {
	if err := possessionv1.RegisterSessionServiceServer(
		api.NewSessionAPI(m.service),
		possessionv1.WithMux(mux),
	); err != nil {
		panic(fmt.Errorf("register POS session service: %w", err))
	}
}

func (m *Module) GetAnonymousRoutes() []string {
	return []string{}
}
