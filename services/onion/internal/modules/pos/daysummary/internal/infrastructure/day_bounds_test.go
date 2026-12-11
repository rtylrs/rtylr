package infrastructure

import (
	"testing"
	"time"
)

// The day is the business's calendar day. In Beirut (UTC+2 in December) it
// runs from 22:00 UTC the evening before, so an 23:30 local sale lands on the
// right day instead of the next one.
func TestDayBoundsFollowTheBusinessTimeZone(t *testing.T) {
	beirut, err := time.LoadLocation("Asia/Beirut")
	if err != nil {
		t.Fatalf("load zone: %v", err)
	}
	start, end, err := dayBounds("2026-12-11", beirut, time.Time{})
	if err != nil {
		t.Fatalf("dayBounds: %v", err)
	}
	if want := time.Date(2026, 12, 10, 22, 0, 0, 0, time.UTC); !start.Equal(want) {
		t.Errorf("start = %s, want %s", start, want)
	}
	if want := time.Date(2026, 12, 11, 22, 0, 0, 0, time.UTC); !end.Equal(want) {
		t.Errorf("end = %s, want %s", end, want)
	}
}

// With no date, "today" is the business's today: at 23:30 UTC on the 11th it
// is already the 12th in Beirut.
func TestDayBoundsDefaultToTodayInTheBusinessTimeZone(t *testing.T) {
	beirut, err := time.LoadLocation("Asia/Beirut")
	if err != nil {
		t.Fatalf("load zone: %v", err)
	}
	now := time.Date(2026, 12, 11, 23, 30, 0, 0, time.UTC)
	start, _, err := dayBounds("", beirut, now)
	if err != nil {
		t.Fatalf("dayBounds: %v", err)
	}
	if want := time.Date(2026, 12, 11, 22, 0, 0, 0, time.UTC); !start.Equal(want) {
		t.Errorf("start = %s, want %s (the 12th in Beirut)", start, want)
	}
}
