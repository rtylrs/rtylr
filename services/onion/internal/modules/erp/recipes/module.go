package recipes

import (
	"context"
	"database/sql"
	"fmt"
	"net/http"

	"github.com/voxire/onion/internal/modules/erp/recipes/internal/api"
	"github.com/voxire/onion/internal/modules/erp/recipes/internal/application"
	"github.com/voxire/onion/internal/modules/erp/recipes/internal/infrastructure"
	erprecipev1 "github.com/voxire/voxie/gen/go/erp/recipe/v1"
)

type Module struct {
	service *application.Service
}

func NewModule(_ context.Context, db *sql.DB) *Module {
	return &Module{service: application.NewService(infrastructure.NewRepository(db))}
}

func (m *Module) RegisterAPI(mux *http.ServeMux) {
	if err := erprecipev1.RegisterRecipeServiceServer(api.NewRecipeAPI(m.service), erprecipev1.WithMux(mux)); err != nil {
		panic(fmt.Errorf("register ERP recipe service: %w", err))
	}
}

func (m *Module) GetAnonymousRoutes() []string {
	return []string{}
}
