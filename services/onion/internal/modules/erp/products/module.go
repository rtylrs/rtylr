package products

import (
	"context"
	"database/sql"
	"fmt"
	"net/http"

	"github.com/voxire/onion/internal/modules/erp/products/internal/api"
	"github.com/voxire/onion/internal/modules/erp/products/internal/application"
	"github.com/voxire/onion/internal/modules/erp/products/internal/catalog"
	moduleinfra "github.com/voxire/onion/internal/modules/erp/products/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/posoperator"
	erpproductv1 "github.com/voxire/voxie/gen/go/erp/product/v1"
	posproductv1 "github.com/voxire/voxie/gen/go/pos/product/v1"
)

type Module struct {
	service    *application.Service
	catalog    *catalog.Module
	repository *moduleinfra.Repository
	gate       *posoperator.Gate
}

func (m *Module) SetCatalogOnlineOrdering(onlineOrdering func(context.Context, int64) (bool, error)) {
	m.catalog.SetOnlineOrdering(onlineOrdering)
}

func NewModule(ctx context.Context, db *sql.DB) *Module {
	repo := moduleinfra.NewRepository(db)
	return &Module{
		service:    application.NewService(repo),
		catalog:    catalog.NewModule(ctx, db),
		repository: repo,
	}
}

func (m *Module) RegisterAPI(mux *http.ServeMux) {
	// Keep the generated server for the contract routes, but use a raw-body
	// adapter for PUT updates so optional JSON fields retain wire presence.
	generatedMux := http.NewServeMux()
	productAPI := api.NewProductAPI(m.service)
	if err := erpproductv1.RegisterProductServiceServer(
		productAPI,
		erpproductv1.WithMux(generatedMux),
	); err != nil {
		panic(fmt.Errorf("register ERP product service: %w", err))
	}
	mux.Handle("PUT /erp/product/v1/products/{id}", http.HandlerFunc(productAPI.UpdateProductHTTP))
	mux.Handle("/erp/product/v1/", generatedMux)
	if err := posproductv1.RegisterProductServiceServer(
		&api.POSProductAPI{Service: m.service, Gate: m.gate},
		posproductv1.WithMux(mux),
	); err != nil {
		panic(fmt.Errorf("register POS product service: %w", err))
	}
	m.catalog.RegisterAPI(mux)
}

// WithRegisterGate lets the POS Register list products under Use the
// Register, checked against the PIN employee when the till sends their token.
func (m *Module) WithRegisterGate(gate *posoperator.Gate) *Module {
	m.gate = gate
	return m
}

func (m *Module) GetAnonymousRoutes() []string {
	return []string{"/pos/menu-item/v1/menu-items/public"}
}

// SalesProduct returns a current active product quote for one business.
// Missing or inactive products return sql.ErrNoRows; cost and supplier fields are excluded.
func (m *Module) SalesProduct(ctx context.Context, businessID, productID int64) (name, sku, price, tax string, err error) {
	return m.repository.SalesProduct(ctx, businessID, productID)
}

// ProductStockAvailability returns inventory tracking and current available stock for an active product.
func (m *Module) ProductStockAvailability(ctx context.Context, businessID, productID int64) (trackInventory, allowBackorder bool, available float64, err error) {
	return m.repository.ProductStockAvailability(ctx, businessID, productID)
}
