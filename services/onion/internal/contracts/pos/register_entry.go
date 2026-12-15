package pos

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
}
