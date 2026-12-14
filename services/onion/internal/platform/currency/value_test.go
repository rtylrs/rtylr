package currency

import (
	"errors"
	"math/big"
	"testing"
)

func TestBaseValueIsExact(t *testing.T) {
	cases := []struct {
		amount Amount
		rate   string
		want   *big.Rat
	}{
		{895_000_000, "89500", big.NewRat(10, 1)},
		// 1,000,000 LBP is 11.1731843... dollars, kept as a fraction.
		{1_000_000_000, "89500", big.NewRat(2000, 179)},
		// 3.075 KWD at 0.3075 per dollar is exactly 10 dollars.
		{3_075, "0.3075", big.NewRat(10, 1)},
		{12_340, "1", big.NewRat(1234, 100)},
	}
	for _, c := range cases {
		got, err := BaseValue(c.amount, c.rate)
		if err != nil || got.Cmp(c.want) != 0 {
			t.Errorf("BaseValue(%d, %s) = %v, %v; want %v", c.amount, c.rate, got, err, c.want)
		}
	}
	for _, bad := range []string{"", "0", "-1", "1e3", "abc"} {
		if _, err := BaseValue(1_000, bad); !errors.Is(err, ErrInvalidRate) {
			t.Errorf("BaseValue at rate %q: err = %v, want ErrInvalidRate", bad, err)
		}
	}
}
