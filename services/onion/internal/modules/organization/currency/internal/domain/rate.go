package domain

import (
	"errors"
	"math/big"
	"strconv"
	"strings"
	"time"
)

var (
	// ErrInvalidRate is returned for a rate that is not a positive decimal with
	// at most 14 whole digits and 10 decimals.
	ErrInvalidRate = errors.New("invalid exchange rate")
	// ErrBaseRate is returned when setting a rate for the base currency, whose
	// rate is always 1.
	ErrBaseRate = errors.New("the base currency has no exchange rate")
	// ErrNoOverride is returned when clearing an override that is not set.
	ErrNoOverride = errors.New("no override is set")
	// ErrBaseRefused is returned by a rate source that will not publish rates
	// against a base currency at all, as opposed to failing for a while.
	ErrBaseRefused = errors.New("the rate source does not publish this base currency")
)

// Rate sources, as the API and the change log name them.
const (
	SourceAuto          = "auto"
	SourceManual        = "manual"
	SourceManualCleared = "manual_cleared"
	SourceNone          = "none"
)

// rateScale is the number of decimals a stored rate keeps.
const rateScale = 10

// Bounds on a rate published by a rate source, checked before parsing.
const (
	maxPublishedRateLength = 32
	maxPublishedExponent   = 20
)

// ParseRate checks a rate typed by a person or sent by a client and returns it
// in its canonical form: no leading zeros, no trailing decimal zeros.
func ParseRate(value string) (string, error) {
	s := strings.TrimSpace(value)
	whole, fraction, _ := strings.Cut(s, ".")
	if whole == "" || len(whole) > 14 || len(fraction) > rateScale || !digits(whole) || (fraction != "" && !digits(fraction)) || strings.Count(s, ".") > 1 || strings.HasSuffix(s, ".") {
		return "", ErrInvalidRate
	}
	r, ok := new(big.Rat).SetString(s)
	if !ok || r.Sign() <= 0 {
		return "", ErrInvalidRate
	}
	return Canonical(s), nil
}

// Canonical trims a stored or typed decimal to its shortest exact form, so
// "89500.0000000000" and "89500" compare equal.
func Canonical(value string) string {
	s := strings.TrimSpace(value)
	if s == "" {
		return ""
	}
	whole, fraction, hasFraction := strings.Cut(s, ".")
	whole = strings.TrimLeft(whole, "0")
	if whole == "" {
		whole = "0"
	}
	if hasFraction {
		fraction = strings.TrimRight(fraction, "0")
	}
	if fraction == "" {
		return whole
	}
	return whole + "." + fraction
}

func digits(s string) bool {
	for i := 0; i < len(s); i++ {
		if s[i] < '0' || s[i] > '9' {
			return false
		}
	}
	return s != ""
}

// ExchangeRate is a currency's rate for one business. Rates are canonical
// decimal strings; an empty string means none is known.
type ExchangeRate struct {
	Code         string
	MinorUnits   int
	AutoRate     string
	AutoRateAt   time.Time
	ManualRate   string
	ManualRateAt time.Time
}

// InUse returns the rate in use and where it comes from: the override while
// one is set, otherwise the latest automatic rate.
func (r ExchangeRate) InUse() (rate, source string, at time.Time) {
	switch {
	case r.ManualRate != "":
		return r.ManualRate, SourceManual, r.ManualRateAt
	case r.AutoRate != "":
		return r.AutoRate, SourceAuto, r.AutoRateAt
	default:
		return "", SourceNone, time.Time{}
	}
}

// RateChange is one entry in a business's change log for a currency.
type RateChange struct {
	ID           int64
	PreviousRate string
	Rate         string
	Source       string
	ChangedBy    int64
	ChangedAt    time.Time
}

// RoundRate reads a rate published by a rate source, which may carry more
// decimals or an exponent, rounds it half away from zero to the decimals a
// stored rate keeps, and checks it like any other rate.
//
// The text comes from a third party, so its size is bounded before it is
// parsed: big.Rat builds an exponent literally, and "1e-999999999" alone would
// need hundreds of megabytes.
func RoundRate(value string) (string, error) {
	s := strings.TrimSpace(value)
	if len(s) > maxPublishedRateLength {
		return "", ErrInvalidRate
	}
	if i := strings.IndexAny(s, "eE"); i >= 0 {
		exponent, err := strconv.Atoi(strings.TrimPrefix(s[i+1:], "+"))
		if err != nil || exponent > maxPublishedExponent || exponent < -maxPublishedExponent {
			return "", ErrInvalidRate
		}
	}
	r, ok := new(big.Rat).SetString(s)
	if !ok || r.Sign() <= 0 {
		return "", ErrInvalidRate
	}
	return ParseRate(r.FloatString(rateScale))
}
