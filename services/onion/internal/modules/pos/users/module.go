package users

import (
	"context"
	"database/sql"
	"fmt"
	"net/http"

	"github.com/voxire/onion/internal/modules/pos/users/internal/api"
	"github.com/voxire/onion/internal/modules/pos/users/internal/application"
	moduleinfra "github.com/voxire/onion/internal/modules/pos/users/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/posoperator"
	posuserv1 "github.com/voxire/voxie/gen/go/pos/user/v1"
)

type Module struct {
	service    *application.Service
	repository *moduleinfra.Repository
	operator   *posoperator.Signer
	gate       *posoperator.Gate
}

func NewModule(_ context.Context, db *sql.DB) *Module {
	repo := moduleinfra.NewRepository(db)
	return &Module{service: application.NewService(repo, moduleinfra.NewPINAttemptStore(db)), repository: repo}
}

func (m *Module) RegisterAPI(mux *http.ServeMux) {
	if err := posuserv1.RegisterUserServiceServer(
		&api.UserAPI{Service: m.service, Operator: m.operator, Gate: m.gate},
		posuserv1.WithMux(mux),
	); err != nil {
		panic(fmt.Errorf("register POS user service: %w", err))
	}
}

func (m *Module) GetAnonymousRoutes() []string { return []string{} }

func (m *Module) WithAuthorizationVersionReader(reader func(context.Context, int64, int64) (int64, error)) *Module {
	m.repository.WithAuthorizationVersionReader(reader)
	return m
}

func (m *Module) WithBusinessMemberReader(reader func(context.Context, int64, int64) (bool, error)) *Module {
	m.repository.WithBusinessMemberReader(reader)
	return m
}

// WithOperatorSigner lets verify-pin return the signed PIN employee token.
func (m *Module) WithOperatorSigner(signer *posoperator.Signer) *Module {
	m.operator = signer
	return m
}

// WithRegisterGate lets the POS Register list the staff at its location under
// Use the Register, checked against the PIN employee when the till sends their
// token.
func (m *Module) WithRegisterGate(gate *posoperator.Gate) *Module {
	m.gate = gate
	return m
}

// OperatorOnRoster reports whether a PIN token's POS roster row is still the
// employee's active row at the location. Register entries check it.
func (m *Module) OperatorOnRoster(ctx context.Context, businessID, locationID, userID, posUserID int64) (bool, error) {
	return m.service.OperatorOnRoster(ctx, businessID, locationID, userID, posUserID)
}
