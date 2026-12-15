package domain

import (
	"errors"
	"testing"
	"time"
)

func TestResolveReportDateRangeBeirutBounds(t *testing.T) {
	now := time.Date(2026, 12, 11, 23, 30, 0, 0, time.UTC) // 2026-12-12 01:30 in Asia/Beirut

	from, to, startUTC, endUTC, tz, err := ResolveReportDateRange("", "", "Asia/Beirut", now)
	if err != nil {
		t.Fatalf("default range: %v", err)
	}
	if tz != "Asia/Beirut" {
		t.Fatalf("timezone = %q, want Asia/Beirut", tz)
	}
	if to != "2026-12-12" || from != "2026-11-12" {
		t.Fatalf("range = %s..%s, want 2026-11-12..2026-12-12", from, to)
	}
	wantStart := time.Date(2026, 11, 11, 22, 0, 0, 0, time.UTC)
	wantEnd := time.Date(2026, 12, 12, 22, 0, 0, 0, time.UTC)
	if !startUTC.Equal(wantStart) || !endUTC.Equal(wantEnd) {
		t.Fatalf("UTC bounds = [%s, %s), want [%s, %s)", startUTC, endUTC, wantStart, wantEnd)
	}

	_, _, _, _, _, err = ResolveReportDateRange("2026-12-15", "2026-12-10", "Asia/Beirut", now)
	if !errors.Is(err, ErrRegisterInvalidDateRange) {
		t.Fatalf("inverted range error = %v, want ErrRegisterInvalidDateRange", err)
	}
}

func TestParseRegisterCashOutGroupBy(t *testing.T) {
	if g, err := ParseRegisterCashOutGroupBy(""); err != nil || g != RegisterCashOutGroupByType {
		t.Fatalf("empty group_by = (%q, %v), want (type, nil)", g, err)
	}
	for _, want := range []RegisterCashOutGroupBy{
		RegisterCashOutGroupByType,
		RegisterCashOutGroupByCategory,
		RegisterCashOutGroupBySupplier,
		RegisterCashOutGroupByLocation,
	} {
		if g, err := ParseRegisterCashOutGroupBy(string(want)); err != nil || g != want {
			t.Fatalf("group_by %q = (%q, %v)", want, g, err)
		}
	}
	if _, err := ParseRegisterCashOutGroupBy("cashier"); !errors.Is(err, ErrRegisterInvalidGroupBy) {
		t.Fatalf("invalid group_by error = %v, want ErrRegisterInvalidGroupBy", err)
	}
}
