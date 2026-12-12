package cashmovements

import (
	"context"
	"database/sql"
	"fmt"
	"net/http"

	moduleinfra "github.com/voxire/onion/internal/modules/pos/cashmovements/internal/infrastructure"

	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/api"
	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/application"
	poscashv1 "github.com/voxire/voxie/gen/go/pos/cash/v1"
)

type Module struct {
	service *application.Service
}

// NewModule takes Organization's read of a business's base currency, which
// every entry records next to its own currency.
func NewModule(ctx context.Context, db *sql.DB, baseCurrency func(context.Context, int64) (string, error)) *Module {
	return &Module{service: application.NewService(ctx, moduleinfra.NewRepository(db, baseCurrency))}
}

func (m *Module) RegisterAPI(mux *http.ServeMux) {
	if err := poscashv1.RegisterCashServiceServer(
		api.NewCashAPI(m.service),
		poscashv1.WithMux(mux),
	); err != nil {
		panic(fmt.Errorf("register POS cash service: %w", err))
	}
}

func (m *Module) GetAnonymousRoutes() []string {
	return []string{}
}
