package infrastructure

import (
	"testing"

	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/domain"
)

// Finance reads no reason codes: the journal text says why in words, with
// everything the cashier typed.
func TestFinanceReadsTheReasonInWordsWithTheNote(t *testing.T) {
	for name, tc := range map[string]struct{ reason, description, note, want string }{
		"a built-in reason":                {reason: "small_purchase", want: "Small purchase"},
		"a built-in reason and a note":     {reason: "change_for_till", note: "From the bank", want: "Change for till · From the bank"},
		"the owner's own reason":           {reason: "Bank run", note: "Friday", want: "Bank run · Friday"},
		"an owner's own label like a code": {reason: "milk_run", note: "Two crates", want: "milk_run · Two crates"},
		"a built-in delivery":              {reason: "delivery_cost", want: "Delivery cost"},
		"a built-in correction":            {reason: "count_correction", want: "Count correction"},
		"an Arabic reason":                 {reason: "سلفة موظف", note: "كريم", want: "سلفة موظف · كريم"},
		"other says nothing by itself":     {reason: "other", note: "Found in a jacket", want: "Found in a jacket"},
		"other with no note":               {reason: "other"},
		"a drop's note":                    {note: "Evening drop", want: "Evening drop"},
		"what it was for":                  {description: "Light bulbs", want: "Light bulbs"},
		"reason, what it was for, note":    {reason: "small_purchase", description: "Light bulbs", note: "Two boxes", want: "Small purchase · Light bulbs · Two boxes"},
		"an older till's typed reason":     {reason: " Milk ", want: "Milk"},
		"the same words are not doubled":   {reason: "Milk", description: "Milk", want: "Milk"},
		"nothing said":                     {},
	} {
		t.Run(name, func(t *testing.T) {
			entry := domain.CashMovement{Reason: &tc.reason, Description: &tc.description, Note: &tc.note}
			if got := entryNote(entry); got != tc.want {
				t.Fatalf("got %q, want %q", got, tc.want)
			}
		})
	}
	if got := entryNote(domain.CashMovement{}); got != "" {
		t.Fatalf("an entry with nothing said reads %q", got)
	}
}
