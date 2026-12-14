package domain

import (
	"errors"
	"math/big"
	"strings"

	"github.com/voxire/onion/internal/platform/currency"
)

// Why a Register entry's rate needs a manager's look. The entry is recorded
// either way: a rate is never a reason to refuse cash that already moved.
const (
	// RateFlagGap marks an entry whose till rate differs from the server's
	// rate in use by more than the business's threshold.
	RateFlagGap = "gap"
	// RateFlagNoServerRate marks an entry in a currency the server has no
	// rate for, so nothing could check the rate it was recorded at.
	RateFlagNoServerRate = "no_server_rate"
)

// ErrInvalidRate is a till rate that is not a positive decimal a rate column
// can keep (14 whole digits, 10 decimals).
var ErrInvalidRate = errors.New("invalid exchange rate")

// RateDecision is how an entry's rate and base amount are recorded.
type RateDecision struct {
	// Rate is the rate the entry is recorded at; empty when none is known.
	Rate string
	// ServerRate is the server's rate in use, kept when the till sent its own.
	ServerRate string
	// Flag is RateFlagGap, RateFlagNoServerRate or empty.
	Flag string
	// GapPercent is how far Rate is from ServerRate, set when both are known.
	GapPercent *big.Rat
	// BaseAmount is nil when no rate is known.
	BaseAmount *currency.Amount
}

// ParseTillRate checks a rate a till sent and returns it canonical: "89500"
// for "89500.00". An empty rate stays empty.
func ParseTillRate(value string) (string, error) {
	s := strings.TrimSpace(value)
	if s == "" {
		return "", nil
	}
	whole, fraction, hasDot := strings.Cut(s, ".")
	if len(whole) == 0 || len(whole) > 14 || len(fraction) > 10 || (hasDot && fraction == "") || !isDigits(whole) || (fraction != "" && !isDigits(fraction)) {
		return "", ErrInvalidRate
	}
	r, ok := new(big.Rat).SetString(s)
	if !ok || r.Sign() <= 0 {
		return "", ErrInvalidRate
	}
	whole = strings.TrimLeft(whole, "0")
	if whole == "" {
		whole = "0"
	}
	fraction = strings.TrimRight(fraction, "0")
	if fraction == "" {
		return whole, nil
	}
	return whole + "." + fraction, nil
}

// DecideRate picks the rate an entry of amount in quote's currency is
// recorded at, and whether a manager should look at it.
//
// The base currency is always at rate 1. Otherwise the till's rate wins when
// it sent one (an entry made offline keeps the rate the till had), and the
// server's rate in use is kept beside it; a gap above the business's
// threshold, or no server rate to compare with, sets the flag. With no till
// rate the server's rate is used. tillRate must come from ParseTillRate.
func DecideRate(amount currency.Amount, quote currency.Quote, tillRate string) (RateDecision, error) {
	var out RateDecision
	switch {
	case quote.Currency.Code == quote.Base.Code:
		out.Rate = "1"
	case tillRate != "":
		out.Rate = tillRate
		if quote.Rate == "" {
			out.Flag = RateFlagNoServerRate
			break
		}
		out.ServerRate = quote.Rate
		gap, err := currency.RateGapPercent(tillRate, quote.Rate)
		if err != nil {
			return RateDecision{}, err
		}
		out.GapPercent = gap
		if gap.Cmp(threshold(quote.RateGapReviewPercent)) > 0 {
			out.Flag = RateFlagGap
		}
	case quote.Rate != "":
		out.Rate = quote.Rate
	default:
		out.Flag = RateFlagNoServerRate
	}
	if out.Rate == "" {
		return out, nil
	}
	base, err := currency.ToBase(amount, out.Rate, quote.Base.MinorUnits)
	if err != nil {
		return RateDecision{}, err
	}
	out.BaseAmount = &base
	return out, nil
}

// threshold reads the business's rate gap threshold, falling back to the
// default for a value that is not a decimal.
func threshold(percent string) *big.Rat {
	if r, ok := new(big.Rat).SetString(strings.TrimSpace(percent)); ok && r.Sign() >= 0 {
		return r
	}
	r, _ := new(big.Rat).SetString(currency.DefaultRateGapReviewPercent)
	return r
}

func isDigits(s string) bool {
	for i := 0; i < len(s); i++ {
		if s[i] < '0' || s[i] > '9' {
			return false
		}
	}
	return s != ""
}
