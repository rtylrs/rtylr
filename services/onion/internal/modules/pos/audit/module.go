package audit

import (
	"context"
	"database/sql"
	"fmt"
	"net/http"

	moduleinfra "github.com/voxire/onion/internal/modules/pos/audit/internal/infrastructure"

	"github.com/voxire/onion/internal/modules/pos/audit/internal/api"
	"github.com/voxire/onion/internal/modules/pos/audit/internal/application"
	"github.com/voxire/onion/internal/platform/poshistory"
	posauditv1 "github.com/voxire/voxie/gen/go/pos/audit/v1"
)

type Module struct {
	service *application.Service
	till    api.TillIdentifier
}

func NewModule(ctx context.Context, db *sql.DB) *Module {
	return &Module{service: application.NewService(ctx, moduleinfra.NewRepository(db))}
}

// WithTill sets how a History read from a till learns who is reading: the
// Register gate, which checks the PIN employee's token.
func (m *Module) WithTill(till api.TillIdentifier) *Module {
	m.till = till
	return m
}

func (m *Module) RegisterAPI(mux *http.ServeMux) {
	if err := posauditv1.RegisterAuditServiceServer(
		api.NewAuditAPI(m.service, m.till),
		posauditv1.WithMux(mux),
	); err != nil {
		panic(fmt.Errorf("register POS audit service: %w", err))
	}
}

// History is the POS History writer other modules record their till events
// through.
func (m *Module) History() poshistory.Recorder {
	return m.service
}

func (m *Module) GetAnonymousRoutes() []string {
	return []string{}
}
