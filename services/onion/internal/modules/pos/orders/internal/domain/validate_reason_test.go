package domain

import (
	"errors"
	"strings"
	"testing"

	"github.com/voxire/onion/internal/platform/poshistory"
)

func TestValidateReason(t *testing.T) {
	accepted := []struct{ reason, note string }{
		{"", ""},
		{"customer_left", ""},
		{"Spilled drink", "table 4"},
		{poshistory.ReasonOther, "burnt toast"},
		{strings.Repeat("é", MaxReasonLength), strings.Repeat("n", MaxNoteLength)},
	}
	for _, c := range accepted {
		if err := ValidateReason(c.reason, c.note); err != nil {
			t.Fatalf("ValidateReason(%q, %q) = %v, want accepted", c.reason, c.note, err)
		}
	}
	refused := []struct{ name, reason, note string }{
		{"other with no note", poshistory.ReasonOther, ""},
		{"other with a blank note", " other ", "  \n"},
		{"reason too long", strings.Repeat("é", MaxReasonLength+1), ""},
		{"note too long", "promotion", strings.Repeat("n", MaxNoteLength+1)},
	}
	for _, c := range refused {
		var reasonErr *ReasonError
		if err := ValidateReason(c.reason, c.note); !errors.As(err, &reasonErr) {
			t.Fatalf("%s: err = %v, want a ReasonError", c.name, err)
		}
	}
}
