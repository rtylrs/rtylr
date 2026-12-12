package cashmovements

import (
	"context"
	"database/sql"
	"fmt"
	"net/http"

	moduleinfra "github.com/voxire/onion/internal/modules/pos/cashmovements/internal/infrastructure"

	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/api"
	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/application"
	"github.com/voxire/onion/internal/platform/posoperator"
	poscashv1 "github.com/voxire/voxie/gen/go/pos/cash/v1"
)

type Module struct {
	service  *application.Service
	operator *posoperator.Signer
	access   api.EmployeeAccess
	roster   api.RosterReader
}

// NewModule takes Organization's read of a business's base currency, which
// every entry records next to its own currency.
func NewModule(ctx context.Context, db *sql.DB, baseCurrency func(context.Context, int64) (string, error)) *Module {
	return &Module{service: application.NewService(ctx, moduleinfra.NewRepository(db, baseCurrency))}
}

func (m *Module) RegisterAPI(mux *http.ServeMux) {
	if err := poscashv1.RegisterCashServiceServer(
		&api.CashAPI{Service: m.service, Operator: m.operator, Access: m.access, Roster: m.roster},
		poscashv1.WithMux(mux),
	); err != nil {
		panic(fmt.Errorf("register POS cash service: %w", err))
	}
}

func (m *Module) GetAnonymousRoutes() []string {
	return []string{}
}

// WithOperator lets a Register entry name the PIN employee: signer checks the
// token verify-pin issued, access loads that employee's permissions, and
// roster confirms their POS roster row is still active.
func (m *Module) WithOperator(signer *posoperator.Signer, access api.EmployeeAccess, roster func(ctx context.Context, businessID, locationID, userID, posUserID int64) (bool, error)) *Module {
	m.operator = signer
	m.access = access
	m.roster = roster
	return m
}
