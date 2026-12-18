package purchase_orders

import (
	"context"
	"database/sql"
	"fmt"
	"net/http"

	"github.com/voxire/onion/internal/modules/erp/purchase_orders/internal/api"
	"github.com/voxire/onion/internal/modules/erp/purchase_orders/internal/application"
	moduleinfra "github.com/voxire/onion/internal/modules/erp/purchase_orders/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/posoperator"
	erppurchaseorderv1 "github.com/voxire/voxie/gen/go/erp/purchase_order/v1"
	pospurchaseorderv1 "github.com/voxire/voxie/gen/go/pos/purchase_order/v1"
)

type Module struct {
	service  *application.Service
	register *application.RegisterService
	repo     *moduleinfra.Repository
	gate     *posoperator.Gate
}

func NewModule(_ context.Context, db *sql.DB) *Module {
	repo := moduleinfra.NewRepository(db)
	return &Module{repo: repo, service: application.NewService(repo), register: application.NewRegisterService(repo)}
}

func (m *Module) RegisterAPI(mux *http.ServeMux) {
	if err := erppurchaseorderv1.RegisterPurchaseOrderServiceServer(
		api.NewPurchaseOrderAPI(m.service),
		erppurchaseorderv1.WithMux(mux),
	); err != nil {
		panic(fmt.Errorf("register ERP purchase order service: %w", err))
	}
	if err := pospurchaseorderv1.RegisterPurchaseOrderServiceServer(
		&api.POSPurchaseOrderAPI{Service: m.register, Gate: m.gate},
		pospurchaseorderv1.WithMux(mux),
	); err != nil {
		panic(fmt.Errorf("register POS purchase order service: %w", err))
	}
}

// WithRegisterGate lets the POS Register list a supplier's open purchase
// orders under Use the Register, checked against the PIN employee when the
// till sends their token.
func (m *Module) WithRegisterGate(gate *posoperator.Gate) *Module {
	m.gate = gate
	return m
}

func (m *Module) GetAnonymousRoutes() []string {
	return []string{}
}

// Exists validates a current business-scoped reference without exposing ERP records or write authority.
func (m *Module) Exists(ctx context.Context, businessID, id int64) (bool, error) {
	return m.repo.Exists(ctx, businessID, id)
}
