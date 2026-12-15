package domain

import (
	"math"
	"testing"

	"github.com/voxire/onion/internal/platform/money"
)

func TestParseThousandthsIsExactToThreePlaces(t *testing.T) {
	for in, want := range map[string]Thousandths{
		"1.235": 1235, "1.23": 1230, "1.2": 1200, "7": 7000, "0.001": 1, " 12.500 ": 12500,
		"895000": 895_000_000, "9223372036854775.807": math.MaxInt64,
	} {
		got, err := ParseThousandths(in)
		if err != nil || got != want {
			t.Errorf("ParseThousandths(%q) = %d, %v; want %d", in, got, err, want)
		}
	}
	for _, in := range []string{"", "1.2345", "1.23.4", "1.230abc", "-1.000", ".5", "1.", "1e3", "99999999999999999999", "9223372036854775.808", "9223372036854775.999", "9223372036854776"} {
		if got, err := ParseThousandths(in); err == nil {
			t.Errorf("ParseThousandths(%q) = %d, want an error", in, got)
		}
	}
}

func TestThousandthsWritesThreePlaces(t *testing.T) {
	for v, want := range map[Thousandths]string{1235: "1.235", 1230: "1.230", 5: "0.005", 0: "0.000", -1235: "-1.235", 895_000_000: "895000.000"} {
		if got := v.String(); got != want {
			t.Errorf("%d.String() = %q, want %q", int64(v), got, want)
		}
	}
}

func TestTwoPlaceAmountsWidenWithoutChangingValue(t *testing.T) {
	if got := ThousandthsFromCents(money.Amount(1250)); got != 12500 || got.String() != "12.500" {
		t.Fatalf("12.50 widened to %s", got)
	}
	if ThousandthsFromCents(money.Amount(1250)).HasThirdPlace() || !Thousandths(1235).HasThirdPlace() {
		t.Fatal("HasThirdPlace is wrong")
	}
}
