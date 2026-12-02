package pos

import "errors"

// OrderSnapshot is a POS order as other modules read it to follow its status.
type OrderSnapshot struct {
	ID            int64
	LocationID    int64
	Number        string
	Status        string
	PaymentStatus string
	// ItemStatuses are the kitchen states of the order's lines.
	ItemStatuses []string
	// MenuItemIDs are the products ordered.
	MenuItemIDs []int64
}

var (
	// ErrOrderNotFound is an order of another business, or none.
	ErrOrderNotFound = errors.New("pos order not found")
	// ErrOrderStatusRejected is a status the POS will not set this way.
	ErrOrderStatusRejected = errors.New("pos order status change refused")
)
