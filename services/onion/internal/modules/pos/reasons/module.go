// Package reasons serves the reasons a cashier picks from when voiding,
// refunding or discounting an order, edited by the owner in Dash.
package reasons

import (
	"context"
	"database/sql"
	"fmt"
	"net/http"

	"github.com/voxire/onion/internal/modules/pos/reasons/internal/api"
	"github.com/voxire/onion/internal/modules/pos/reasons/internal/application"
	"github.com/voxire/onion/internal/modules/pos/reasons/internal/infrastructure"
	posreasonv1 "github.com/voxire/voxie/gen/go/pos/reason/v1"
)

type Module struct {
	service *application.Service
}

func NewModule(_ context.Context, db *sql.DB) *Module {
	return &Module{service: application.NewService(infrastructure.NewRepository(db))}
}

func (m *Module) RegisterAPI(mux *http.ServeMux) {
	if err := posreasonv1.RegisterReasonServiceServer(api.NewReasonAPI(m.service), posreasonv1.WithMux(mux)); err != nil {
		panic(fmt.Errorf("register POS reason service: %w", err))
	}
}

func (m *Module) GetAnonymousRoutes() []string {
	return []string{}
}
