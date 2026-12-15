package erp

import "time"

// WasteCostBasis describes how a wasted stock entry's unit cost was determined.
type WasteCostBasis string

const (
	WasteCostBasisCostLayer   WasteCostBasis = "cost_layer"
	WasteCostBasisProductCost WasteCostBasis = "product_cost"
	WasteCostBasisMissing     WasteCostBasis = "missing"
)

// RegisterPOSLocationInput passes business-scoped POS location metadata from
// Insights into the ERP waste reader so stock_locations rows can map cleanly
// back to POS locations without cross-module SQL joins.
type RegisterPOSLocationInput struct {
	ID          int64
	Name        string
	WarehouseID int64
}

// RegisterLegacyWasteInput carries one legacy pos_stock_movements waste row
// into the ERP waste reader for tenant-scoped product and cost resolution.
type RegisterLegacyWasteInput struct {
	ID                  int64
	BranchID            int64
	BranchName          string
	ProductID           int64
	QuantityThousandths int64
	CreatedAt           time.Time
}

// RegisterWasteRow is one normalized, cost-evaluated waste entry returned to Insights.
type RegisterWasteRow struct {
	ProductID           int64
	ProductName         string
	ProductUnit         string
	LocationKey         string
	LocationName        string
	QuantityThousandths int64
	Currency            string
	UnitCostMicros      int64
	CostBasis           WasteCostBasis
}
