package domain

import (
	"errors"
	"strings"
	"time"

	"github.com/voxire/onion/internal/platform/currency"
)

var (
	ErrRegisterLocationNotFound = errors.New("register location not found")
	ErrRegisterInvalidGroupBy   = errors.New("invalid register cash out group_by")
	ErrRegisterInvalidDateRange = errors.New("invalid register date range")
	ErrRegisterSourceMissing    = errors.New("register insights source not configured")
)

type RegisterCashOutGroupBy string

const (
	RegisterCashOutGroupByType     RegisterCashOutGroupBy = "type"
	RegisterCashOutGroupByCategory RegisterCashOutGroupBy = "category"
	RegisterCashOutGroupBySupplier RegisterCashOutGroupBy = "supplier"
	RegisterCashOutGroupByLocation RegisterCashOutGroupBy = "location"
)

func ParseRegisterCashOutGroupBy(raw string) (RegisterCashOutGroupBy, error) {
	switch strings.ToLower(strings.TrimSpace(raw)) {
	case "", "type":
		return RegisterCashOutGroupByType, nil
	case "category":
		return RegisterCashOutGroupByCategory, nil
	case "supplier":
		return RegisterCashOutGroupBySupplier, nil
	case "location":
		return RegisterCashOutGroupByLocation, nil
	default:
		return "", ErrRegisterInvalidGroupBy
	}
}

type RegisterLocation struct {
	ID       int64
	Name     string
	IsActive bool
	Currency string
}

type CurrencyTotal struct {
	Currency   string
	Amount     currency.Amount
	MinorUnits int
}

type CashOutGroup struct {
	Key                    string
	Label                  string
	IsUnassigned           bool
	EntryCount             int64
	Totals                 []CurrencyTotal
	BaseTotals             []CurrencyTotal
	MissingBaseAmountCount int64
}

type CashOutQuery struct {
	From       string
	To         string
	LocationID *int64
	GroupBy    RegisterCashOutGroupBy
	Page       int32
	Limit      int32
}

type CashOutReport struct {
	From                   string
	To                     string
	Timezone               string
	GroupBy                RegisterCashOutGroupBy
	EntryCount             int64
	Totals                 []CurrencyTotal
	BaseTotals             []CurrencyTotal
	MissingBaseAmountCount int64
	Groups                 []CashOutGroup
	TotalGroups            int64
	Page                   int32
	Limit                  int32
}

// ResolveReportDateRange interprets YYYY-MM-DD bounds in the business's
// reporting time zone and returns the half-open UTC window [startUTC, endUTC).
func ResolveReportDateRange(fromStr, toStr, timezone string, now time.Time) (fromDate, toDate string, startUTC, endUTC time.Time, resolvedTZ string, err error) {
	tz := strings.TrimSpace(timezone)
	if tz == "" {
		tz = "UTC"
	}
	loc, loadErr := time.LoadLocation(tz)
	if loadErr != nil {
		loc = time.UTC
		tz = "UTC"
	}

	if now.IsZero() {
		now = time.Now().UTC()
	}
	localNow := now.In(loc)
	today := time.Date(localNow.Year(), localNow.Month(), localNow.Day(), 0, 0, 0, 0, loc)

	var fromDay, toDay time.Time
	toStr = strings.TrimSpace(toStr)
	fromStr = strings.TrimSpace(fromStr)

	if toStr == "" {
		toDay = today
	} else {
		toDay, err = time.ParseInLocation(time.DateOnly, toStr, loc)
		if err != nil {
			return "", "", time.Time{}, time.Time{}, "", ErrRegisterInvalidDateRange
		}
	}

	if fromStr == "" {
		fromDay = toDay.AddDate(0, 0, -30)
	} else {
		fromDay, err = time.ParseInLocation(time.DateOnly, fromStr, loc)
		if err != nil {
			return "", "", time.Time{}, time.Time{}, "", ErrRegisterInvalidDateRange
		}
	}

	if fromDay.After(toDay) {
		return "", "", time.Time{}, time.Time{}, "", ErrRegisterInvalidDateRange
	}

	startUTC = time.Date(fromDay.Year(), fromDay.Month(), fromDay.Day(), 0, 0, 0, 0, loc).UTC()
	endUTC = time.Date(toDay.Year(), toDay.Month(), toDay.Day()+1, 0, 0, 0, 0, loc).UTC()
	return fromDay.Format(time.DateOnly), toDay.Format(time.DateOnly), startUTC, endUTC, tz, nil
}
