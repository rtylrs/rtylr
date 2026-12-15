package pos

import "context"

// RegisterEntryRecordedType is the fact a Register entry publishes when it is
// recorded at a till whose business posts Register entries to Finance.
// Finance posts it to the journal as one balanced entry, at most once per
// Register entry.
const RegisterEntryRecordedType = "pos_register_entry_recorded"

// RegisterEntrySubjectType names the subject of a RegisterEntryRecordedType
// fact. The subject id is the Register entry's id.
const RegisterEntrySubjectType = "pos_register_entry"

// Places a Register entry moves cash between, as the fact names them.
const (
	// RegisterPlaceDrawer is the drawer of a till at the entry's location.
	RegisterPlaceDrawer = "drawer"
	// RegisterPlaceSafe is the safe of the entry's location.
	RegisterPlaceSafe = "safe"
	// RegisterPlaceOutside is cash entering or leaving the business.
	RegisterPlaceOutside = "outside"
	// RegisterPlaceExchange is the other side of a currency swap.
	RegisterPlaceExchange = "exchange"
)

// Register entry types, as the fact names them.
const (
	RegisterEntryDrop    = "drop"
	RegisterEntryCashIn  = "cash_in"
	RegisterEntryCashOut = "cash_out"
	RegisterEntryExpense = "expense"
	RegisterEntrySwapOut = "swap_out"
	RegisterEntrySwapIn  = "swap_in"
)

// RecordedRegisterEntry is a Register entry as Finance needs it to post the
// cash it moved. Amount is a decimal string in Currency with three decimal
// places, exactly as the till stored it; it is never converted.
type RecordedRegisterEntry struct {
	LocationID   int64  `json:"location_id"`
	LocationName string `json:"location_name"`
	SessionID    int64  `json:"session_id"`
	Type         string `json:"type"`
	From         string `json:"from"`
	To           string `json:"to"`
	Amount       string `json:"amount"`
	Currency     string `json:"currency"`
	OccurredOn   string `json:"occurred_on"`
	Description  string `json:"description"`
	// BaseAmount is the entry's value in BaseCurrency at ExchangeRate, the
	// rate it was recorded at. All three are empty when no rate was known.
	BaseAmount   string `json:"base_amount,omitempty"`
	BaseCurrency string `json:"base_currency,omitempty"`
	ExchangeRate string `json:"exchange_rate,omitempty"`
	// CategoryID is the Finance expense category of an expense, zero for none.
	CategoryID      int64  `json:"category_id,omitempty"`
	ReferenceNumber string `json:"reference_number,omitempty"`
	ReceiptName     string `json:"receipt_name,omitempty"`
	ReceiptURL      string `json:"receipt_url,omitempty"`
}

// RegisterExpenses turns an expense paid at the till into a Finance expense.
// Finance implements it.
type RegisterExpenses interface {
	// ExpenseCategoryExists reports whether the category is the business's.
	ExpenseCategoryExists(ctx context.Context, businessID, categoryID int64) (bool, error)
	// RecordRegisterExpense creates the Finance expense of a Register entry.
	// It is idempotent per entry, because the POS calls it right after the
	// entry is stored and the fact above delivers the same entry again. A
	// repeat that carries a receipt photo fills an empty one.
	RecordRegisterExpense(ctx context.Context, businessID, entryID int64, entry RecordedRegisterEntry) error
}
