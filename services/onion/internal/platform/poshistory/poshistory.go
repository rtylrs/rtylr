// Package poshistory is the one way a module adds a line to the POS History.
//
// The History is append-only and written only by the server: a line is never
// updated or deleted, and a correction is a new line whose CorrectsID points
// at the line it corrects. The POS audit module implements Recorder; every
// module that records a till event takes a Recorder and calls it after its
// own write succeeds.
package poshistory

import (
	"context"
	"encoding/json"
	"errors"
	"strings"
)

// Actions recorded today. Each later phase adds its own.
const (
	ActionRegisterEntryRecorded = "register.entry.recorded"
	ActionRegisterReceiptAdded  = "register.entry.receipt_attached"
	// ActionRegisterEntryReviewed is a manager's review of an expense paid at
	// the till, made in Finance: one line per review, with what it changed.
	ActionRegisterEntryReviewed = "register.entry.reviewed"
	// ActionRegisterRateFlagged marks a Register entry whose exchange rate a
	// manager should look at, such as one made offline at a rate far from
	// the server's. The entry itself is recorded either way.
	ActionRegisterRateFlagged = "register.entry.rate_flagged"
	// ActionRegisterCurrencySwapped is a currency swap inside the drawer:
	// one line for the swap, beside the recorded line of each of its legs.
	ActionRegisterCurrencySwapped = "register.currency.swapped"
	// ActionSessionCloseCounted is one currency of a register close: what
	// the drawer should have held, what was counted and the difference.
	ActionSessionCloseCounted = "session.close.counted"

	// Order events: what was done to an order after it was taken.
	ActionOrderVoided     = "order.voided"
	ActionOrderItemVoided = "order.item_voided"
	ActionOrderRefunded   = "order.refunded"
	ActionOrderDiscounted = "order.discounted"
	ActionOrderSplit      = "order.split"
	ActionOrderMoved      = "order.moved"
	// ActionOrderChanged is an unpaid order saved again with other items or
	// at another table: what was removed, what was added, and where it moved.
	ActionOrderChanged = "order.changed"
	// ActionSaleCashRateFlagged marks one currency of a sale's cash whose
	// exchange rate a manager should look at, as for a Register entry.
	ActionSaleCashRateFlagged = "sale.cash.rate_flagged"
)

// ReasonOther is the reason a cashier picks when none on the owner's list
// fits. A line with it always carries the cashier's note.
const ReasonOther = "other"

// Entity types a line can point at.
const (
	EntityRegisterEntry = "register_entry"
	EntitySession       = "session"
	EntityOrder         = "order"
)

// Event is one line of the History. BusinessID, BranchID, EmployeeID,
// Action, EntityType and Key are required.
type Event struct {
	BusinessID int64
	BranchID   int64
	TerminalID *int64
	SessionID  *int64
	// EmployeeID is the staff member who acted: the PIN employee when a PIN
	// token was used, otherwise the signed-in account.
	EmployeeID int64
	// PosUserID is the PIN employee's POS account, when one was used.
	PosUserID *int64
	// RecordedByUserID is the login the device was signed in with.
	RecordedByUserID int64
	Action           string
	EntityType       string
	EntityID         *int64
	Reason           string
	Note             string
	// Before and After are the record as it was and as it became. Either may
	// be nil: a new record has no Before.
	Before any
	After  any
	// CorrectsID is the earlier line this one corrects.
	CorrectsID *int64
	// CorrectsKey names that line by its Key when its id is not at hand. The
	// recorder looks it up in the same business. A line that is not found
	// leaves the new one without a link.
	CorrectsKey string
	// Key identifies the event so a retried write lands once per business,
	// such as the action and the record id.
	Key string
}

// Recorder adds lines to the History.
type Recorder interface {
	Record(ctx context.Context, event Event) error
	// After returns the after state of the business's line with this key,
	// and whether that line exists. A caller retrying a write uses it to
	// tell which lines it still owes.
	After(ctx context.Context, businessID int64, key string) (json.RawMessage, bool, error)
}

// ErrInvalidEvent is returned for an event missing a required field.
var ErrInvalidEvent = errors.New("poshistory: invalid event")

// Validate reports whether the event has every required field.
func (e Event) Validate() error {
	if e.BusinessID <= 0 || e.BranchID <= 0 || e.EmployeeID <= 0 ||
		strings.TrimSpace(e.Action) == "" || strings.TrimSpace(e.EntityType) == "" ||
		strings.TrimSpace(e.Key) == "" {
		return ErrInvalidEvent
	}
	return nil
}

// State encodes a Before or After value as JSON, or nil when there is none.
func State(value any) (json.RawMessage, error) {
	if value == nil {
		return nil, nil
	}
	raw, err := json.Marshal(value)
	if err != nil {
		return nil, err
	}
	if string(raw) == "null" {
		return nil, nil
	}
	return raw, nil
}
