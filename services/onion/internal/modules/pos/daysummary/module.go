package daysummary

import (
	"context"
	"database/sql"
	"fmt"
	"net/http"

	moduleinfra "github.com/voxire/onion/internal/modules/pos/daysummary/internal/infrastructure"

	"github.com/voxire/onion/internal/modules/pos/daysummary/internal/api"
	"github.com/voxire/onion/internal/modules/pos/daysummary/internal/application"
	possummaryv1 "github.com/voxire/voxie/gen/go/pos/day_summary/v1"
)

type Module struct {
	service *application.Service
}

func NewModule(ctx context.Context, db *sql.DB) *Module {
	return &Module{service: application.NewService(ctx, moduleinfra.NewRepository(db))}
}

// NewModuleWithTimezone reads each business's reporting time zone so a day
// summary covers the business's calendar day.
func NewModuleWithTimezone(ctx context.Context, db *sql.DB, timezone func(context.Context, int64) (string, error)) *Module {
	return &Module{service: application.NewService(ctx, moduleinfra.NewRepository(db).WithTimezone(timezone))}
}

func (m *Module) RegisterAPI(mux *http.ServeMux) {
	if err := possummaryv1.RegisterDaySummaryServiceServer(
		api.NewDaySummaryAPI(m.service),
		possummaryv1.WithMux(mux),
	); err != nil {
		panic(fmt.Errorf("register POS day summary service: %w", err))
	}
}

func (m *Module) GetAnonymousRoutes() []string {
	return []string{}
}
