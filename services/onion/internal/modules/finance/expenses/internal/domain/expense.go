package domain

import (
	"errors"
	"strings"
	"time"
)

var (
	ErrExpenseNotFound          = errors.New("expense not found")
	ErrCategoryNotFound         = errors.New("expense category not found")
	ErrCategoryNameTaken        = errors.New("expense category name already in use")
	ErrCategoryInUse            = errors.New("expense category still has expenses")
	ErrInvalidStatusTransition  = errors.New("invalid expense status transition")
	ErrApprovedExpenseImmutable = errors.New("approved expense is immutable")
	// ErrRegisterExpenseKept is a delete of an expense paid at the till.
	ErrRegisterExpenseKept = errors.New("an expense from the register cannot be deleted")
	// ErrRegisterExpenseNeedsReview is an edit or an approval of an expense
	// paid at the till through the actions meant for one entered in Finance.
	ErrRegisterExpenseNeedsReview = errors.New("an expense from the register is confirmed or corrected in its review")
	// ErrRegisterExpenseNotRejectable is a rejection of an expense paid at the
	// till.
	ErrRegisterExpenseNotRejectable = errors.New("an expense from the register cannot be rejected yet")
	// ErrSourceExists is an expense already created from the same source.
	ErrSourceExists = errors.New("expense source already recorded")
)

// ValidateExpenseStatusTransition allows pending expenses to be approved or
// rejected. Approved and rejected are terminal review outcomes; they may be
// repeated idempotently but cannot be changed into another outcome.
func ValidateExpenseStatusTransition(current, next string) error {
	if current == next {
		return nil
	}
	if current == "pending" && (next == "approved" || next == "rejected") {
		return nil
	}
	return ErrInvalidStatusTransition
}

// ValidateExpenseReview refuses every change of status of an expense paid at
// the till: a manager confirms or corrects it, and cannot reject it yet. The
// Register entry posted its cash to the journal, and nothing reverses that
// posting. A rejected expense would leave the two disagreeing.
func ValidateExpenseReview(expense Expense, next string) error {
	switch {
	case !expense.FromRegister():
		return nil
	case next == "rejected":
		return ErrRegisterExpenseNotRejectable
	default:
		return ErrRegisterExpenseNeedsReview
	}
}

// FromRegister reports whether a cashier paid the expense at the till.
func (e Expense) FromRegister() bool {
	return e.SourceType == SourceRegisterEntry
}

// NeedsRate reports whether the expense has no value in base, the business's
// own currency, yet. Finance totals add amounts up as one currency, so it must
// not count until it is given its value. OriginalCurrency is only set when
// what was paid was not the business's own currency.
func (e Expense) NeedsRate(base string) bool {
	return e.OriginalCurrency != "" && !strings.EqualFold(e.Currency, base)
}

type Expense struct {
	ID              int64
	OwnerID         int64
	BusinessID      int64
	CategoryID      *int64
	Amount          float64
	Currency        string
	Description     string
	Vendor          string
	PaymentMethod   string
	ReceiptURL      string
	IsTaxDeductible bool
	TaxAmount       float64
	Notes           string
	ExpenseDate     time.Time
	Status          string
	CreatedAt       time.Time
	UpdatedAt       time.Time
	// Reference is the number on the receipt.
	Reference string
	// SourceType and SourceID name the record the expense came from, such as
	// SourceRegisterEntry. Empty for one entered in Finance.
	SourceType   string
	SourceID     *int64
	ReviewStatus string
	// OriginalAmount is what was paid in OriginalCurrency when that is not
	// Currency; ExchangeRate is how much of it one unit of Currency bought.
	OriginalAmount   *float64
	OriginalCurrency string
	ExchangeRate     string
	// ReviewVersion counts the reviews of an expense paid at the till. The
	// three below describe the last one; ReviewReason is empty when it was
	// confirmed as recorded.
	ReviewVersion int32
	ReviewedBy    int64
	ReviewedAt    time.Time
	ReviewReason  string
}

const (
	// SourceRegisterEntry marks an expense a cashier paid at the till.
	SourceRegisterEntry = "pos_register_entry"
	// ReviewPending is an expense waiting for a manager to look at it. It
	// counts in the meantime.
	ReviewPending = "pending"
)

// RegisterExpense is a Register entry as the expense it becomes. Amounts are
// exact decimal strings.
type RegisterExpense struct {
	BusinessID       int64
	EntryID          int64
	CategoryID       *int64
	Amount           string
	Currency         string
	Description      string
	Vendor           string
	Reference        string
	ReceiptURL       string
	ExpenseDate      time.Time
	Status           string
	OriginalAmount   string
	OriginalCurrency string
	ExchangeRate     string
}

type ExpenseCategory struct {
	ID         int64
	OwnerID    int64
	BusinessID int64
	Name       string
	Color      string
	CreatedAt  time.Time
}

// CategoryPick is what the POS Register shows of an expense category.
type CategoryPick struct {
	ID    int64
	Name  string
	Color string
}

// ExpenseCategoryInput carries the writable fields of a category.
type ExpenseCategoryInput struct {
	OwnerID    int64
	BusinessID int64
	Name       string
	Color      string
}

type ExpenseInput struct {
	OwnerID         int64
	BusinessID      int64
	CategoryID      *int64
	Amount          float64
	Currency        string
	Description     string
	Vendor          string
	PaymentMethod   string
	ReceiptURL      string
	IsTaxDeductible bool
	TaxAmount       float64
	Notes           string
	ExpenseDate     time.Time
}

type ExpenseUpdateInput struct {
	ID              int64
	OwnerID         int64
	BusinessID      int64
	CategoryID      *int64
	Amount          float64
	Currency        string
	Description     string
	Vendor          string
	PaymentMethod   string
	ReceiptURL      string
	IsTaxDeductible bool
	TaxAmount       float64
	Notes           string
	ExpenseDate     time.Time
}
