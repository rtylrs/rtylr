// Package currency owns the cash currencies each business accepts besides its
// base currency, which stays on the business record.
package currency

import (
	"context"
	"database/sql"
	"fmt"
	"net/http"

	"github.com/voxire/onion/internal/modules/organization/currency/internal/api"
	"github.com/voxire/onion/internal/modules/organization/currency/internal/application"
	moduleinfra "github.com/voxire/onion/internal/modules/organization/currency/internal/infrastructure"
	hubcurrencyv1 "github.com/voxire/voxie/gen/go/hub/currency/v1"
)

// BaseCurrencyReader returns a business's base currency code.
type BaseCurrencyReader func(ctx context.Context, businessID int64) (string, error)

type Module struct {
	service *application.Service
}

// NewModule builds the module. base reads the business's base currency from
// the business record.
func NewModule(db *sql.DB, base BaseCurrencyReader) *Module {
	return &Module{service: application.NewService(moduleinfra.NewRepository(db), application.BaseCurrencyReader(base))}
}

func (m *Module) RegisterAPI(mux *http.ServeMux) {
	if err := hubcurrencyv1.RegisterCurrencyServiceServer(
		api.NewCurrencyAPI(m.service),
		hubcurrencyv1.WithMux(mux),
	); err != nil {
		panic(fmt.Errorf("register currency service: %w", err))
	}
}

func (m *Module) GetAnonymousRoutes() []string {
	return []string{}
}
