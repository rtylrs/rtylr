package infrastructure

import (
	"testing"

	"github.com/voxire/onion/internal/platform/currency"
	"github.com/voxire/onion/internal/platform/money"
)

// A session kept in a three decimal currency adds its Register totals to
// sales kept in cents, so the third decimal rounds half away from zero.
func TestToCentsRoundsHalfAwayFromZero(t *testing.T) {
	cases := []struct {
		in   string
		want money.Amount
	}{
		{"1.005", 101},
		{"1.004", 100},
		{"-1.005", -101},
		{"-1.004", -100},
		{"20.000", 2000},
	}
	for _, c := range cases {
		amount, err := currency.ParseAmount(c.in)
		if err != nil {
			t.Fatalf("parse %s: %v", c.in, err)
		}
		if got := toCents(amount); got != c.want {
			t.Errorf("toCents(%s) = %d, want %d", c.in, got, c.want)
		}
	}
}
