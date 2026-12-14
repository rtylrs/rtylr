package domain

import (
	"errors"
	"time"
)

var (
	ErrInvoiceNotFound      = errors.New("invoice not found")
	ErrInvoiceNotDraft      = errors.New("invoice is not in draft status")
	ErrInvalidInvoiceDate   = errors.New("due date must be on or after issue date")
	ErrDiscountExceedsTotal = errors.New("discount must not exceed the invoice subtotal")
	// ErrInvalidInvoiceAmounts wraps amounts, rates or a discount type an
	// invoice cannot be written with; the message says which.
	ErrInvalidInvoiceAmounts = errors.New("invalid invoice amounts")

	// ErrInvoiceSourceExists is a second invoice for a record that already
	// has one, such as a POS order charged twice to an account.
	ErrInvoiceSourceExists = errors.New("an invoice already exists for this source")

	ErrInvalidInvoiceStatus = errors.New("invoice status is not a known status")
	// ErrInvoiceStatusNotSettable reports a status-only write aimed at a status
	// that is derived from the recorded payments.
	ErrInvoiceStatusNotSettable = errors.New("invoice status is set by recording a payment")
)

type Invoice struct {
	ID            int64
	OwnerID       int64
	BusinessID    int64
	InvoiceNumber string
	ClientName    string
	ClientEmail   string
	ClientAddress string
	ClientTaxID   string
	CustomerID    *int64
	ProjectID     *int64 // Work project the invoice bills; nil when untagged
	CreatedBy     int64  // who created it; 0 for older and generated invoices
	// SourceType and SourceID name the record another module created the
	// invoice from (a POS order on a customer's account); empty for invoices
	// made in Finance.
	SourceType     string
	SourceID       int64
	Status         string
	IssueDate      time.Time
	DueDate        time.Time
	PaidDate       *time.Time
	Currency       string
	Subtotal       float64
	DiscountType   string
	DiscountValue  float64
	DiscountAmount float64
	TaxRate        float64
	TaxAmount      float64
	Total          float64
	AmountPaid     float64
	AmountDue      float64
	Notes          string
	Terms          string
	CreatedAt      time.Time
	UpdatedAt      time.Time
	Items          []InvoiceItem
	Payments       []Payment
}

type InvoiceInput struct {
	CustomerID    int64
	ProjectID     int64 // Work project to tag; 0 leaves the invoice untagged
	CreatedBy     int64 // who is creating it; 0 for generated invoices
	ClientName    string
	ClientEmail   string
	ClientAddress string
	ClientTaxID   string
	IssueDate     string
	DueDate       string
	Currency      string
	DiscountType  string
	DiscountValue float64
	TaxRate       float64
	Notes         string
	Terms         string
	Items         []InvoiceItemInput
}

type InvoiceUpdateInput struct {
	CustomerID    *int64
	ProjectID     *int64 // nil keeps the current project, 0 clears it, else sets it
	ClientName    string
	ClientEmail   string
	ClientAddress string
	ClientTaxID   string
	IssueDate     string
	DueDate       string
	Currency      string
	DiscountType  string
	DiscountValue float64
	TaxRate       float64
	Notes         string
	Terms         string
	Items         []InvoiceItemInput
}
