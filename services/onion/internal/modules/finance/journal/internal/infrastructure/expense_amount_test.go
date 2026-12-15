package infrastructure

import (
	"testing"

	"github.com/voxire/onion/internal/modules/finance/journal/internal/domain"
)

// A release widens the expenses' amount column while the code before it still
// serves, so posting reads an expense kept at two places or at three.
func TestExpenseAmountReadsTwoPlacesAndThree(t *testing.T) {
	for in, want := range map[string]domain.Thousandths{
		"12.50": 12500, "12.500": 12500, "1.235": 1235, "895000.00": 895_000_000, "0.00": 0, "-5.00": -5000,
	} {
		if got, err := expenseAmount(in); err != nil || got != want {
			t.Errorf("expenseAmount(%q) = %d, %v; want %d", in, got, err, want)
		}
	}
	for _, in := range []string{"", "1.2345", "abc"} {
		if got, err := expenseAmount(in); err == nil {
			t.Errorf("expenseAmount(%q) = %d, want an error", in, got)
		}
	}
}
