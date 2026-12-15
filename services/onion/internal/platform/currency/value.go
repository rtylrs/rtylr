package currency

import "math/big"

// BaseValue is amount at rate, in whole units of the base currency, exactly:
// 895000 LBP at 89500 is 10. Unlike ToBase nothing is rounded, so a sum of
// several currencies loses nothing before it is compared.
func BaseValue(amount Amount, rate string) (*big.Rat, error) {
	r, ok := parseRate(rate)
	if !ok {
		return nil, ErrInvalidRate
	}
	value := big.NewRat(int64(amount), scale)
	return value.Quo(value, r), nil
}
