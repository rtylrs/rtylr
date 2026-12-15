package domain

import (
	"errors"
	"time"

	"github.com/voxire/onion/internal/platform/currency"
)

var (
	ErrLocationNotFound = errors.New("location not found")
	ErrTerminalNotFound = errors.New("terminal not found")
	ErrSessionNotFound  = errors.New("session not found")
	// ErrCurrencyNotAccepted is returned for an entry in a currency that is
	// neither the business's base, one it accepts, nor the location's own.
	ErrCurrencyNotAccepted = errors.New("currency not accepted at this location")
	// ErrTooManyDecimals is an amount with more decimals than its currency
	// takes, such as 1.005 US dollars.
	ErrTooManyDecimals = errors.New("amount has more decimals than its currency takes")
	// ErrInvalidEntry wraps every validation failure, so callers answer 400.
	ErrInvalidEntry = errors.New("invalid register entry")
	// ErrDuplicateEntry reports that the client entry id was already recorded.
	ErrDuplicateEntry = errors.New("register entry already recorded")
	// ErrEntryNotFound is a Register entry that is not this business's, not
	// at this location, or not a Register entry at all.
	ErrEntryNotFound = errors.New("register entry not found")
	// ErrReceiptAttached is a Register entry that already has another photo.
	ErrReceiptAttached = errors.New("register entry already has a receipt photo")
	// ErrCategoryNotFound is an expense category that is not this business's.
	ErrCategoryNotFound = errors.New("expense category not found")
	// ErrExpensesUnavailable is an expense at a business whose Register
	// entries do not reach Finance: recording it would lose the expense.
	ErrExpensesUnavailable = errors.New("expenses are not available at this till")
	// ErrCustomerNotFound is a customer payment or deposit for a customer the
	// business does not have.
	ErrCustomerNotFound = errors.New("customer not found")
	// ErrEntryNotApplied is a customer entry that was recorded but could not
	// yet be applied to the customer's account. The till retries the same
	// entry, which applies it then.
	ErrEntryNotApplied = errors.New("register entry recorded but not yet applied to the customer")
)

// Register entry types. Paid out and paid in were stored as pickup and
// adjustment before the Register; both legacy endpoints now write these.
const (
	TypeDrop    = "drop"
	TypeCashIn  = "cash_in"
	TypeCashOut = "cash_out"
	// TypeExpense is cash out that also becomes a Finance expense.
	TypeExpense = "expense"
	// TypeSwapOut and TypeSwapIn are the two legs of a currency swap: one
	// currency leaves the drawer and another comes in. They share a swap key
	// and are only ever recorded together.
	TypeSwapOut = "swap_out"
	TypeSwapIn  = "swap_in"
	// TypeCustomerPayment is a customer paying what they owe: it pays their
	// open invoices, and what is left over becomes their store credit.
	TypeCustomerPayment = "customer_payment"
	// TypeCustomerDeposit is money a customer leaves to spend later, kept as
	// their store credit.
	TypeCustomerDeposit = "customer_deposit"
)

// IsCustomerType reports whether an entry type is money from a customer.
func IsCustomerType(entryType string) bool {
	return entryType == TypeCustomerPayment || entryType == TypeCustomerDeposit
}

// Payment methods. Card, Whish and OMT are only taken from customers, and
// leave the drawer alone.
const (
	PaymentMethodCash  = "cash"
	PaymentMethodCard  = "card"
	PaymentMethodWhish = "whish"
	PaymentMethodOMT   = "omt"
)

// Review states. Entries take effect at once; review happens afterwards.
// ReviewNone marks rows that predate review.
const (
	ReviewNone    = "none"
	ReviewPending = "pending"
)

type CashMovement struct {
	ID               int64
	BusinessID       int64
	BranchID         int64
	TerminalID       *int64
	SessionID        int64
	EmployeeID       int64
	RecordedByUserID *int64
	PosUserID        *int64
	ClientEntryID    *string
	// SwapKey links the two legs of a currency swap; nil on other entries.
	SwapKey *string
	Type    string
	// CustomerID is the customer on a customer payment or deposit; zero on
	// every other entry.
	CustomerID int64
	Amount     currency.Amount
	Currency   string
	// MinorUnits is how many decimals the currency's amounts carry.
	MinorUnits int
	// ExchangeRate is how much of Currency one unit of the base buys. Empty
	// when no rate was known.
	ExchangeRate string
	// ServerExchangeRate is the business's rate in use when the entry
	// reached the server, kept when the till sent its own.
	ServerExchangeRate string
	// RateFlag is RateFlagGap, RateFlagNoServerRate or empty.
	RateFlag string
	// BaseAmount is nil when the rate used was never recorded.
	BaseAmount     *currency.Amount
	BaseCurrency   string
	BaseMinorUnits int
	PaymentMethod  string
	// CategoryID is the Finance expense category of an expense.
	CategoryID      *int64
	From            Place
	To              Place
	ReferenceNumber *string
	ReceiptName     *string
	AttachmentURL   *string
	Description     *string
	Reason          *string
	ReviewStatus    string
	ApprovedBy      *int64
	OccurredAt      *time.Time
	CreatedAt       time.Time
}

type CreateCashMovementInput struct {
	BusinessID       int64
	BranchID         int64
	TerminalID       *int64
	SessionID        int64
	EmployeeID       int64
	RecordedByUserID int64
	// PosUserID is the PIN employee's roster row, set only when a verified PIN
	// employee token named them. Nil means the entry names the device account.
	PosUserID     *int64
	ClientEntryID *string
	// SwapKey is set on, and only on, the legs of a currency swap.
	SwapKey *string
	Type    string
	// CustomerID is set on, and only on, customer payments and deposits.
	CustomerID int64
	Amount     currency.Amount
	// Currency is the location's currency when empty.
	Currency string
	// TillRate is the rate the till used, from ParseTillRate. Empty means use
	// the server's rate in use.
	TillRate      string
	PaymentMethod string
	// CategoryID files an expense under a Finance expense category.
	CategoryID *int64
	// Source is where cash in comes from: empty or PlaceOutside, or PlaceSafe.
	// The drawer and the safe themselves come from the session and location.
	Source          string
	ReferenceNumber *string
	ReceiptName     *string
	AttachmentURL   *string
	Description     *string
	Reason          *string
	ReviewStatus    string
	ApprovedBy      *int64
	OccurredAt      *time.Time
	// PostToFinance publishes, with the entry, the fact Finance posts to the
	// journal. The service sets it while the business posts Register entries.
	PostToFinance bool
	// PostingTimezone is the business's reporting time zone, the day the fact
	// posts on. Empty means UTC.
	PostingTimezone string
}
