package domain

import "time"

// Source types for journal entries posted from operational records.
const (
	SourceExpense        = "expense"
	SourceInvoicePayment = "invoice_payment"
)

// OperationalSource is an approved expense or a recorded invoice payment that
// is not in the journal yet.
type OperationalSource struct {
	Kind        string
	ID          int64
	OwnerID     int64
	BusinessID  int64
	Date        string
	Description string
	// Amount is exact to the journal's three places.
	Amount   Thousandths
	Currency string
	// PaidInCash routes the money side to Cash instead of Bank.
	PaidInCash bool
}

// SourceRegisterEntry is a POS Register entry: cash moved between a drawer, a
// safe, the outside of the business, or a currency swap.
const SourceRegisterEntry = "pos_register_entry"

// Register places, as the POS names them.
const (
	RegisterPlaceDrawer   = "drawer"
	RegisterPlaceSafe     = "safe"
	RegisterPlaceOutside  = "outside"
	RegisterPlaceExchange = "exchange"
)

// RegisterPosting is a Register entry to post: the cash it moved from one
// place to another, in its own currency. Amount is the till's decimal string,
// three decimal places.
type RegisterPosting struct {
	EntryID      int64
	BusinessID   int64
	LocationID   int64
	LocationName string
	Type         string
	From         string
	To           string
	Amount       string
	Currency     string
	OccurredOn   string
	Description  string
}

// DispatchedRegisterFact is a Register fact the dispatcher marked dispatched.
// One without a journal entry was held: #1883's journal acknowledged amounts
// with a third decimal place without posting them while the lines kept two.
type DispatchedRegisterFact struct {
	EventID      uint64
	BusinessID   int64
	EntryID      int64
	Payload      []byte
	DispatchedAt time.Time
}
