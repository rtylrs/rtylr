package bills

import (
	"context"
	"database/sql"
	"fmt"
	"net/http"

	moduleinfra "github.com/voxire/onion/internal/modules/finance/bills/internal/infrastructure"

	"github.com/voxire/onion/internal/modules/finance/bills/internal/api"
	"github.com/voxire/onion/internal/modules/finance/bills/internal/application"
	"github.com/voxire/onion/internal/platform/posoperator"
	financebillv1 "github.com/voxire/voxie/gen/go/finance/bill/v1"
	posbillv1 "github.com/voxire/voxie/gen/go/pos/bill/v1"
)

type Module struct {
	service  *application.Service
	register *application.RegisterService
	repo     *moduleinfra.Repository
	gate     *posoperator.Gate
}

func NewModule(ctx context.Context, db *sql.DB) *Module {
	repo := moduleinfra.NewRepository(db)
	return &Module{repo: repo, service: application.NewService(ctx, repo), register: application.NewRegisterService(repo)}
}

func (m *Module) RegisterAPI(mux *http.ServeMux) {
	if err := financebillv1.RegisterBillServiceServer(
		api.NewBillAPI(m.service),
		financebillv1.WithMux(mux),
	); err != nil {
		panic(fmt.Errorf("register finance bill service: %w", err))
	}
	if err := posbillv1.RegisterBillServiceServer(
		&api.POSBillAPI{Service: m.register, Gate: m.gate},
		posbillv1.WithMux(mux),
	); err != nil {
		panic(fmt.Errorf("register POS bill service: %w", err))
	}
}

// WithRegisterGate lets the POS Register list a supplier's open bills under
// Use the Register, checked against the PIN employee when the till sends
// their token.
func (m *Module) WithRegisterGate(gate *posoperator.Gate) *Module {
	m.gate = gate
	return m
}

func (m *Module) GetAnonymousRoutes() []string {
	return []string{}
}

func (m *Module) WithPurchaseOrderReader(read func(context.Context, int64, int64) (bool, error)) *Module {
	m.repo.WithPurchaseOrderReader(read)
	return m
}
