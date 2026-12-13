package domain

import (
	"errors"
	"time"

	"github.com/voxire/onion/internal/platform/money"
)

var (
	ErrLocationNotFound = errors.New("location not found")
	ErrTerminalNotFound = errors.New("terminal not found")
	ErrSessionNotFound  = errors.New("session not found")
	// ErrCurrencyNotAccepted is returned for an entry in a currency other than
	// the location's, until the business can accept more than one.
	ErrCurrencyNotAccepted = errors.New("currency not accepted at this location")
	// ErrInvalidEntry wraps every validation failure, so callers answer 400.
	ErrInvalidEntry = errors.New("invalid register entry")
	// ErrDuplicateEntry reports that the client entry id was already recorded.
	ErrDuplicateEntry = errors.New("register entry already recorded")
	// ErrEntryNotFound is a Register entry that is not this business's, not
	// at this location, or not a Register entry at all.
	ErrEntryNotFound = errors.New("register entry not found")
	// ErrReceiptAttached is a Register entry that already has another photo.
	ErrReceiptAttached = errors.New("register entry already has a receipt photo")
)

// Register entry types. Paid out and paid in were stored as pickup and
// adjustment before the Register; both legacy endpoints now write these.
const (
	TypeDrop    = "drop"
	TypeCashIn  = "cash_in"
	TypeCashOut = "cash_out"
)

const PaymentMethodCash = "cash"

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
	Type             string
	Amount           money.Amount
	Currency         string
	ExchangeRate     string
	// BaseAmount is nil when the rate used was never recorded.
	BaseAmount      *money.Amount
	BaseCurrency    string
	PaymentMethod   string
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
	Type          string
	Amount        money.Amount
	// Currency is the location's currency when empty.
	Currency      string
	PaymentMethod string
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
}
