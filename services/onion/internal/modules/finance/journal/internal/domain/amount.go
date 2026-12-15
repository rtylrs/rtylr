package domain

import (
	"fmt"
	"math"
	"regexp"
	"strconv"
	"strings"

	"github.com/voxire/onion/internal/platform/money"
)

// Thousandths is a journal amount in thousandths of its currency's unit. The
// journal keeps three decimal places, so a currency with three, such as the
// Kuwaiti dinar, posts exactly, and a two place amount is ten times its cents.
type Thousandths int64

// ThousandthsFromCents widens a two place amount without changing its value.
func ThousandthsFromCents(cents money.Amount) Thousandths {
	return Thousandths(cents) * 10
}

var thousandthsPattern = regexp.MustCompile(`^[0-9]+(\.[0-9]{1,3})?$`)

// ParseThousandths reads a non-negative decimal with at most three places.
func ParseThousandths(value string) (Thousandths, error) {
	s := strings.TrimSpace(value)
	if !thousandthsPattern.MatchString(s) {
		return 0, fmt.Errorf("amount %q is not a decimal with at most three places", value)
	}
	whole, fraction, _ := strings.Cut(s, ".")
	fraction += strings.Repeat("0", 3-len(fraction))
	units, err := strconv.ParseInt(whole, 10, 64)
	if err != nil {
		return 0, fmt.Errorf("amount %q: %w", value, err)
	}
	parts, err := strconv.ParseInt(fraction, 10, 64)
	if err != nil {
		return 0, fmt.Errorf("amount %q: %w", value, err)
	}
	if units > math.MaxInt64/1000 || units*1000 > math.MaxInt64-parts {
		return 0, fmt.Errorf("amount %q is too large", value)
	}
	return Thousandths(units*1000 + parts), nil
}

// String writes the amount with exactly three decimal places, as the journal
// line columns store it.
func (t Thousandths) String() string {
	sign, v := "", int64(t)
	if v < 0 {
		sign, v = "-", -v
	}
	return fmt.Sprintf("%s%d.%03d", sign, v/1000, v%1000)
}

// HasThirdPlace reports whether the amount needs the journal's third place.
func (t Thousandths) HasThirdPlace() bool {
	return t%10 != 0
}
