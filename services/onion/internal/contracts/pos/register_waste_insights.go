package pos

import "time"

// RegisterPOSLocationMeta carries POS location metadata used to map stock
// locations back to POS branches in Register Insights waste reports.
type RegisterPOSLocationMeta struct {
	ID          int64
	Name        string
	WarehouseID int64
}

// RegisterLegacyWasteRow represents one historical waste row from pos_stock_movements.
type RegisterLegacyWasteRow struct {
	ID                  int64
	BranchID            int64
	BranchName          string
	ProductID           int64
	QuantityThousandths int64
	CreatedAt           time.Time
}
