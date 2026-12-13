package domain

import (
	"fmt"
	"math/big"
	"time"
)

// RegisterPurchaseOrder is what the POS Register shows of an open purchase
// order: its number, when it is expected and the lines still to arrive.
type RegisterPurchaseOrder struct {
	ID               int64
	PONumber         string
	ExpectedDelivery *time.Time
	Items            []RegisterPurchaseOrderItem
}

// RegisterPurchaseOrderItem is one line of an open order, with exact decimal
// quantities and no costs.
type RegisterPurchaseOrderItem struct {
	ID               int64
	ProductID        int64
	ProductName      string
	Unit             string
	QuantityOrdered  string
	QuantityReceived string
}

// QuantityExpected is what is still to arrive, never below zero, with three
// decimals like the stored quantities.
func (i RegisterPurchaseOrderItem) QuantityExpected() (string, error) {
	ordered, ok := new(big.Rat).SetString(i.QuantityOrdered)
	if !ok {
		return "", fmt.Errorf("purchase order item %d: invalid quantity ordered %q", i.ID, i.QuantityOrdered)
	}
	received, ok := new(big.Rat).SetString(i.QuantityReceived)
	if !ok {
		return "", fmt.Errorf("purchase order item %d: invalid quantity received %q", i.ID, i.QuantityReceived)
	}
	expected := new(big.Rat).Sub(ordered, received)
	if expected.Sign() < 0 {
		expected.SetInt64(0)
	}
	return expected.FloatString(3), nil
}
