// Package currency owns the cash currencies each business accepts besides its
// base currency, which stays on the business record.
package currency

import (
	"context"
	"database/sql"
	"fmt"
	"net/http"
	"time"

	"github.com/voxire/onion/internal/modules/organization/currency/internal/api"
	"github.com/voxire/onion/internal/modules/organization/currency/internal/application"
	moduleinfra "github.com/voxire/onion/internal/modules/organization/currency/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/currency"
	platformjobs "github.com/voxire/onion/internal/platform/jobs"
	"github.com/voxire/onion/internal/platform/logger"
	hubcurrencyv1 "github.com/voxire/voxie/gen/go/hub/currency/v1"
)

// BaseCurrencyReader returns a business's base currency code.
type BaseCurrencyReader func(ctx context.Context, businessID int64) (string, error)

type Module struct {
	service   *application.Service
	refresher *application.Refresher
}

// NewModule builds the module. base reads the business's base currency from
// the business record.
func NewModule(db *sql.DB, base BaseCurrencyReader) *Module {
	repo := moduleinfra.NewRepository(db)
	service := application.NewService(repo, application.BaseCurrencyReader(base)).WithSettings(repo)
	return &Module{
		service:   service,
		refresher: application.NewRefresher(service, repo, moduleinfra.NewOpenERAPI()),
	}
}

// RegisterJobs registers the daily exchange rate refresh, so the worker picks
// it up through platformjobs.AutoRegister. open.er-api.com publishes once a
// day, shortly after midnight UTC.
func (m *Module) RegisterJobs(_ context.Context, registry *platformjobs.Registry) {
	if registry == nil {
		return
	}
	if err := registry.Register(platformjobs.Job{
		Name:        "currency.exchange_rate_refresh",
		Description: "Refresh each business's automatic exchange rates from open.er-api.com.",
		Schedule:    platformjobs.ScheduleFromEnv("CURRENCY_EXCHANGE_RATE_REFRESH_SCHEDULE", "30 1 * * *"),
		Timeout:     30 * time.Minute,
		Handler:     m.refresher.Run,
	}); err != nil {
		logger.Global().Error("Exchange rate refresh job was not registered", logger.Error(err))
	}
}

// Quote answers what a Register entry needs about one currency of a business:
// its decimals, whether the business accepts it, the rate in use and the rate
// gap threshold. It implements currency.QuoteReader for the POS.
func (m *Module) Quote(ctx context.Context, businessID int64, code string) (currency.Quote, error) {
	return m.service.Quote(ctx, businessID, code)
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
