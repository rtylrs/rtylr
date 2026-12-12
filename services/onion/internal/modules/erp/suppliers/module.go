package suppliers

import (
	"context"
	"database/sql"
	"fmt"
	"net/http"

	moduleinfra "github.com/voxire/onion/internal/modules/erp/suppliers/internal/infrastructure"

	"github.com/voxire/onion/internal/modules/erp/suppliers/internal/api"
	"github.com/voxire/onion/internal/modules/erp/suppliers/internal/application"
	"github.com/voxire/onion/internal/platform/posoperator"
	erpsupplierv1 "github.com/voxire/voxie/gen/go/erp/supplier/v1"
	possupplierv1 "github.com/voxire/voxie/gen/go/pos/supplier/v1"
)

type Module struct {
	service *application.Service
	gate    *posoperator.Gate
}

func NewModule(ctx context.Context, db *sql.DB) *Module {
	return &Module{
		service: application.NewService(ctx, moduleinfra.NewRepository(db)),
	}
}

func (m *Module) RegisterAPI(mux *http.ServeMux) {
	if err := erpsupplierv1.RegisterSupplierServiceServer(
		api.NewSupplierAPI(m.service),
		erpsupplierv1.WithMux(mux),
	); err != nil {
		panic(fmt.Errorf("register ERP supplier service: %w", err))
	}
	if err := possupplierv1.RegisterSupplierServiceServer(
		&api.POSSupplierAPI{Service: m.service, Gate: m.gate},
		possupplierv1.WithMux(mux),
	); err != nil {
		panic(fmt.Errorf("register POS supplier service: %w", err))
	}
}

// WithRegisterGate lets the POS Register list and add suppliers under Use the
// Register, checked against the PIN employee when the till sends their token.
func (m *Module) WithRegisterGate(gate *posoperator.Gate) *Module {
	m.gate = gate
	return m
}

func (m *Module) GetAnonymousRoutes() []string {
	return []string{}
}
