package domain

import (
	"errors"
	"time"
)

var ErrSupplierNotFound = errors.New("supplier not found")

type Supplier struct {
	ID           int64
	OwnerID      int64
	BusinessID   int64
	Name         string
	Email        string
	Phone        string
	Address      string
	City         string
	Country      string
	TaxID        string
	PaymentTerms string
	Notes        string
	IsActive     bool
	CreatedAt    time.Time
	UpdatedAt    time.Time
}
type SupplierInput struct {
	Name         string
	Email        string
	Phone        string
	Address      string
	City         string
	Country      string
	TaxID        string
	PaymentTerms string
	Notes        string
	IsActive     bool
}

// SupplierPick is what the POS Register shows of a supplier: enough to pick
// one, nothing from its account details.
type SupplierPick struct {
	ID    int64
	Name  string
	Phone string
}
