// Package currency knows the cash currencies in use today and how many decimal
// places each one has (its ISO 4217 minor units). It is the one place that
// answers "is this a real currency code" and "how many decimals does it take",
// so amounts in the Kuwaiti dinar (3 decimals) or the yen (none) are never
// treated as if every currency had cents.
package currency

import (
	"sort"
	"strings"
)

// Currency is an ISO 4217 code and the number of decimal places its amounts
// carry.
type Currency struct {
	Code       string
	MinorUnits int
}

// Exceptions to the usual two decimal places, from the ISO 4217 table.
var (
	noDecimals    = []string{"BIF", "CLP", "DJF", "GNF", "ISK", "JPY", "KMF", "KRW", "PYG", "RWF", "UGX", "VND", "VUV", "XAF", "XOF", "XPF"}
	threeDecimals = []string{"BHD", "IQD", "JOD", "KWD", "LYD", "OMR", "TND"}
)

// Active ISO 4217 cash currencies. Fund codes, precious metals, special
// drawing rights, test codes and withdrawn currencies are left out: none of
// them is cash a till can hold.
var codes = strings.Fields(`
AED AFN ALL AMD AOA ARS AUD AWG AZN BAM BBD BDT BHD BIF BMD BND BOB BRL BSD BTN
BWP BYN BZD CAD CDF CHF CLP CNY COP CRC CUP CVE CZK DJF DKK DOP DZD EGP ERN ETB
EUR FJD FKP GBP GEL GHS GIP GMD GNF GTQ GYD HKD HNL HTG HUF IDR ILS INR IQD IRR
ISK JMD JOD JPY KES KGS KHR KMF KPW KRW KWD KYD KZT LAK LBP LKR LRD LSL LYD MAD
MDL MGA MKD MMK MNT MOP MRU MUR MVR MWK MXN MYR MZN NAD NGN NIO NOK NPR NZD OMR
PAB PEN PGK PHP PKR PLN PYG QAR RON RSD RUB RWF SAR SBD SCR SDG SEK SGD SHP SLE
SOS SRD SSP STN SVC SYP SZL THB TJS TMT TND TOP TRY TTD TWD TZS UAH UGX USD UYU
UZS VED VES VND VUV WST XAF XCD XCG XOF XPF YER ZAR ZMW ZWG`)

var byCode = func() map[string]Currency {
	table := make(map[string]Currency, len(codes))
	for _, code := range codes {
		table[code] = Currency{Code: code, MinorUnits: 2}
	}
	for _, code := range noDecimals {
		table[code] = Currency{Code: code, MinorUnits: 0}
	}
	for _, code := range threeDecimals {
		table[code] = Currency{Code: code, MinorUnits: 3}
	}
	return table
}()

// Normalize trims and upper-cases a currency code as callers send it.
func Normalize(code string) string {
	return strings.ToUpper(strings.TrimSpace(code))
}

// Lookup returns the currency for a code, in any letter case. ok is false for
// anything that is not an active cash currency.
func Lookup(code string) (Currency, bool) {
	c, ok := byCode[Normalize(code)]
	return c, ok
}

// All returns every known currency, sorted by code.
func All() []Currency {
	all := make([]Currency, 0, len(byCode))
	for _, c := range byCode {
		all = append(all, c)
	}
	sort.Slice(all, func(i, j int) bool { return all[i].Code < all[j].Code })
	return all
}
