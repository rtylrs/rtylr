package expenses

import (
	"context"
	"database/sql"
	"fmt"
	"net/http"

	moduleinfra "github.com/voxire/onion/internal/modules/finance/expenses/internal/infrastructure"

	"github.com/voxire/onion/internal/modules/finance/expenses/internal/api"
	"github.com/voxire/onion/internal/modules/finance/expenses/internal/application"
	"github.com/voxire/onion/internal/platform/posoperator"
	financeexpensesv1 "github.com/voxire/voxie/gen/go/finance/expenses/v1"
	posexpensecategoryv1 "github.com/voxire/voxie/gen/go/pos/expense_category/v1"
)

type Module struct {
	service   *application.Service
	gate      *posoperator.Gate
	fileLinks api.FileLinks
}

func NewModule(ctx context.Context, db *sql.DB) *Module {
	return &Module{service: application.NewService(ctx, moduleinfra.NewRepository(db))}
}

func (m *Module) RegisterAPI(mux *http.ServeMux) {
	expensesAPI := api.NewExpensesAPI(m.service)
	expensesAPI.FileLinks = m.fileLinks
	if err := financeexpensesv1.RegisterExpensesServiceServer(
		expensesAPI,
		financeexpensesv1.WithMux(mux),
	); err != nil {
		panic(fmt.Errorf("register finance expenses service: %w", err))
	}
	if err := posexpensecategoryv1.RegisterExpenseCategoryServiceServer(
		&api.POSExpenseCategoryAPI{Service: m.service, Gate: m.gate},
		posexpensecategoryv1.WithMux(mux),
	); err != nil {
		panic(fmt.Errorf("register POS expense category service: %w", err))
	}
}

// WithRegisterGate lets the POS Register read expense categories under Use
// the Register, checked against the PIN employee when the till sends their
// token.
func (m *Module) WithRegisterGate(gate *posoperator.Gate) *Module {
	m.gate = gate
	return m
}

func (m *Module) WithFileLinks(links api.FileLinks) *Module {
	m.fileLinks = links
	return m
}

func (m *Module) GetAnonymousRoutes() []string {
	return []string{}
}
