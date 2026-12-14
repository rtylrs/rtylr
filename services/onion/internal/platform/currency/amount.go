package currency

import (
	"database/sql/driver"
	"errors"
	"math"
	"math/big"
	"strconv"
	"strings"
)

// ErrInvalidAmount is returned for text that is not a decimal amount with at
// most MaxMinorUnits decimals, or that is too large to hold.
var ErrInvalidAmount = errors.New("invalid currency amount")

// ErrTooManyDecimals is returned when an amount has more decimals than its
// currency takes, such as 1.005 in US dollars.
var ErrTooManyDecimals = errors.New("amount has more decimals than its currency takes")

// MaxMinorUnits is the most decimals any active cash currency takes (the
// Kuwaiti, Bahraini and Jordanian dinars and the Omani rial).
const MaxMinorUnits = 3

const scale = 1000 // 10^MaxMinorUnits

// maxAmount keeps an Amount inside a decimal(19,3) column: 16 whole digits.
const maxAmount = int64(9_999_999_999_999_999)

// Amount is an exact amount in thousandths of a major unit, so a lira, a
// dollar and a Kuwaiti dinar are all held without rounding. Which decimals
// are meaningful depends on the currency: see Fits and Format.
type Amount int64

// ParseAmount reads a decimal string such as "89500000", "12.5" or "1.250".
// Trailing zeros beyond the third decimal are refused like any other digit,
// because no currency keeps them.
func ParseAmount(value string) (Amount, error) {
	s := strings.TrimSpace(value)
	negative := strings.HasPrefix(s, "-")
	s = strings.TrimPrefix(strings.TrimPrefix(s, "-"), "+")
	if s == "" || s == "." {
		return 0, ErrInvalidAmount
	}
	whole, fraction, hasDot := strings.Cut(s, ".")
	if whole == "" {
		whole = "0"
	}
	if !digitsOnly(whole) || (hasDot && (fraction == "" || !digitsOnly(fraction))) || len(fraction) > MaxMinorUnits {
		return 0, ErrInvalidAmount
	}
	fraction += strings.Repeat("0", MaxMinorUnits-len(fraction))
	wholeValue, err := strconv.ParseInt(whole, 10, 64)
	if err != nil || wholeValue > maxAmount/scale {
		return 0, ErrInvalidAmount
	}
	fractionValue, _ := strconv.ParseInt(fraction, 10, 64)
	total := wholeValue*scale + fractionValue
	if total > maxAmount {
		return 0, ErrInvalidAmount
	}
	if negative {
		total = -total
	}
	return Amount(total), nil
}

// AmountFromFloat64 reads an amount a client sent as a JSON number. Any
// number with more than three decimals is refused rather than rounded.
func AmountFromFloat64(value float64) (Amount, error) {
	if math.IsNaN(value) || math.IsInf(value, 0) {
		return 0, ErrInvalidAmount
	}
	return ParseAmount(strconv.FormatFloat(value, 'f', -1, 64))
}

// Fits reports whether the amount has no more decimals than minorUnits.
func (a Amount) Fits(minorUnits int) bool {
	if minorUnits >= MaxMinorUnits {
		return true
	}
	if minorUnits < 0 {
		minorUnits = 0
	}
	step := int64(math.Pow10(MaxMinorUnits - minorUnits))
	return int64(a)%step == 0
}

// Format writes the amount with exactly minorUnits decimals: "89500000" for
// lira with no decimals, "12.50" for dollars, "1.250" for dinars. Digits the
// currency does not take are rounded half away from zero.
func (a Amount) Format(minorUnits int) string {
	if minorUnits > MaxMinorUnits {
		minorUnits = MaxMinorUnits
	}
	if minorUnits < 0 {
		minorUnits = 0
	}
	value := int64(a)
	sign := ""
	if value < 0 {
		sign, value = "-", -value
	}
	step := int64(math.Pow10(MaxMinorUnits - minorUnits))
	units := (value + step/2) / step
	unit := int64(math.Pow10(minorUnits))
	out := sign + strconv.FormatInt(units/unit, 10)
	if minorUnits > 0 {
		frac := strconv.FormatInt(units%unit, 10)
		out += "." + strings.Repeat("0", minorUnits-len(frac)) + frac
	}
	return out
}

// String writes all three decimals, the form the database columns keep.
func (a Amount) String() string {
	return a.Format(MaxMinorUnits)
}

// Float64 is the amount as a JSON number, for contracts that carry floats.
func (a Amount) Float64() float64 {
	return float64(a) / scale
}

// Scan reads a decimal column.
func (a *Amount) Scan(value any) error {
	switch v := value.(type) {
	case nil:
		*a = 0
		return nil
	case []byte:
		parsed, err := ParseAmount(string(v))
		*a = parsed
		return err
	case string:
		parsed, err := ParseAmount(v)
		*a = parsed
		return err
	case int64:
		if v > maxAmount/scale || v < -maxAmount/scale {
			return ErrInvalidAmount
		}
		*a = Amount(v * scale)
		return nil
	default:
		return ErrInvalidAmount
	}
}

// Value writes the amount for a decimal column.
func (a Amount) Value() (driver.Value, error) {
	return a.String(), nil
}

// ToBase converts an amount in some currency into the base currency.
//
// rate is how much of the currency one unit of the base buys (1 USD = 89500
// LBP), so base = amount / rate, rounded half away from zero to the base
// currency's minor units. It is the one conversion every Register entry uses.
func ToBase(amount Amount, rate string, baseMinorUnits int) (Amount, error) {
	r, ok := parseRate(rate)
	if !ok {
		return 0, ErrInvalidRate
	}
	if baseMinorUnits > MaxMinorUnits {
		baseMinorUnits = MaxMinorUnits
	}
	if baseMinorUnits < 0 {
		baseMinorUnits = 0
	}
	// amount is in thousandths; the result is wanted in base minor units.
	units := new(big.Rat).SetFrac(big.NewInt(int64(amount)), big.NewInt(scale))
	units.Quo(units, r)
	units.Mul(units, new(big.Rat).SetInt64(int64(math.Pow10(baseMinorUnits))))
	rounded := roundHalfAway(units)
	if !rounded.IsInt64() {
		return 0, ErrInvalidAmount
	}
	thousandths := rounded.Int64() * int64(math.Pow10(MaxMinorUnits-baseMinorUnits))
	if thousandths > maxAmount || thousandths < -maxAmount {
		return 0, ErrInvalidAmount
	}
	return Amount(thousandths), nil
}

// ErrInvalidRate is returned for a rate that is not a positive decimal.
var ErrInvalidRate = errors.New("invalid exchange rate")

// RateGapPercent returns how far rate is from reference, as a percentage of
// reference: 89500 against 90000 is 0.5555...%. Both must be positive
// decimals.
func RateGapPercent(rate, reference string) (*big.Rat, error) {
	r, ok := parseRate(rate)
	if !ok {
		return nil, ErrInvalidRate
	}
	ref, ok := parseRate(reference)
	if !ok {
		return nil, ErrInvalidRate
	}
	gap := new(big.Rat).Sub(r, ref)
	gap.Abs(gap)
	gap.Quo(gap, ref)
	return gap.Mul(gap, big.NewRat(100, 1)), nil
}

// parseRate reads a plain positive decimal. Exponents are refused: a rate
// comes from a till or the database, never from a float printer.
func parseRate(value string) (*big.Rat, bool) {
	s := strings.TrimSpace(value)
	whole, fraction, hasDot := strings.Cut(s, ".")
	if whole == "" || len(s) > 40 || !digitsOnly(whole) || (hasDot && (fraction == "" || !digitsOnly(fraction))) {
		return nil, false
	}
	r, ok := new(big.Rat).SetString(s)
	if !ok || r.Sign() <= 0 {
		return nil, false
	}
	return r, true
}

func roundHalfAway(r *big.Rat) *big.Int {
	num := new(big.Int).Set(r.Num())
	den := r.Denom()
	negative := num.Sign() < 0
	num.Abs(num)
	// floor(|r| + 1/2) = (2|num| + den) / (2 den)
	num.Mul(num, big.NewInt(2))
	num.Add(num, den)
	out := num.Quo(num, new(big.Int).Mul(den, big.NewInt(2)))
	if negative {
		out.Neg(out)
	}
	return out
}

func digitsOnly(s string) bool {
	if s == "" {
		return false
	}
	for i := 0; i < len(s); i++ {
		if s[i] < '0' || s[i] > '9' {
			return false
		}
	}
	return true
}
