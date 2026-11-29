package domain

import (
	"testing"
	"time"
)

func beirut(t *testing.T, value string) time.Time {
	t.Helper()
	loc, err := time.LoadLocation("Asia/Beirut")
	if err != nil {
		t.Fatalf("load zone: %v", err)
	}
	at, err := time.ParseInLocation("2006-01-02 15:04", value, loc)
	if err != nil {
		t.Fatalf("parse %q: %v", value, err)
	}
	return at
}

func quietWeekdays() DeliverySettings {
	s := DefaultDeliverySettings()
	s.Timezone = "Asia/Beirut"
	s.QuietEnabled = true
	s.QuietStart, s.QuietEnd = "20:00", "08:00"
	s.QuietDays = 0b0111110 // Monday to Friday
	return s
}

func TestQuietUntil(t *testing.T) {
	s := quietWeekdays()
	cases := []struct {
		name string
		at   string
		want string
	}{
		{"daytime is not quiet", "2026-12-01 14:00", "2026-12-01 14:00"},          // Tuesday
		{"evening waits for the morning", "2026-12-01 21:30", "2026-12-02 08:00"}, // Tuesday night
		{"after midnight is still the night before", "2026-12-02 03:00", "2026-12-02 08:00"},
		{"the end is not quiet", "2026-12-02 08:00", "2026-12-02 08:00"},
		{"Friday night runs into Saturday", "2026-12-05 02:00", "2026-12-05 08:00"}, // Saturday 02:00
		{"Saturday night is not a quiet day", "2026-12-05 22:00", "2026-12-05 22:00"},
		{"Sunday night is not a quiet day", "2026-12-07 01:00", "2026-12-07 01:00"}, // Monday 01:00, window of Sunday
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			got := s.QuietUntil(beirut(t, tc.at))
			if want := beirut(t, tc.want); !got.Equal(want) {
				t.Errorf("QuietUntil(%s) = %s, want %s", tc.at, got.In(want.Location()), want)
			}
		})
	}
}

func TestQuietUntilSameDayWindowAndOff(t *testing.T) {
	s := quietWeekdays()
	s.QuietStart, s.QuietEnd = "12:00", "13:00"
	if got, want := s.QuietUntil(beirut(t, "2026-12-01 12:30")), beirut(t, "2026-12-01 13:00"); !got.Equal(want) {
		t.Errorf("lunch window: got %s, want %s", got, want)
	}
	s.QuietEnabled = false
	if got, want := s.QuietUntil(beirut(t, "2026-12-01 12:30")), beirut(t, "2026-12-01 12:30"); !got.Equal(want) {
		t.Errorf("quiet hours off: got %s, want %s", got, want)
	}
}

func TestInstantEmailDueWaitsTheGraceThenQuietHours(t *testing.T) {
	s := quietWeekdays()
	if got, want := s.InstantEmailDue(beirut(t, "2026-12-01 10:00")), beirut(t, "2026-12-01 10:05"); !got.Equal(want) {
		t.Errorf("daytime: got %s, want %s", got, want)
	}
	// 19:58 plus the grace lands in quiet hours.
	if got, want := s.InstantEmailDue(beirut(t, "2026-12-01 19:58")), beirut(t, "2026-12-02 08:00"); !got.Equal(want) {
		t.Errorf("into quiet hours: got %s, want %s", got, want)
	}
}

func TestDigestDue(t *testing.T) {
	s := quietWeekdays()
	s.DigestTime = "08:30"
	if due, _ := s.DigestDue(beirut(t, "2026-12-01 08:00"), nil); due {
		t.Error("due before the summary time")
	}
	due, slot := s.DigestDue(beirut(t, "2026-12-01 08:31"), nil)
	if !due || !slot.Equal(beirut(t, "2026-12-01 08:30")) {
		t.Errorf("after the time: due %v slot %s", due, slot)
	}
	sent := beirut(t, "2026-12-01 08:32")
	if due, _ := s.DigestDue(beirut(t, "2026-12-01 18:00"), &sent); due {
		t.Error("due twice on the same day")
	}
	yesterday := beirut(t, "2026-11-30 08:31")
	if due, _ := s.DigestDue(beirut(t, "2026-12-01 09:00"), &yesterday); !due {
		t.Error("not due the next day")
	}
}

func TestUnknownZoneFallsBackToUTC(t *testing.T) {
	s := DefaultDeliverySettings()
	s.Timezone = "Nowhere/Zone"
	if s.Location() != time.UTC {
		t.Errorf("location = %v, want UTC", s.Location())
	}
}

func TestHoldUntilCoversAPauseAndTheQuietHoursAfterIt(t *testing.T) {
	s := DefaultDeliverySettings()
	s.Timezone = "Asia/Beirut"
	s.QuietEnabled, s.QuietStart, s.QuietEnd, s.QuietDays = true, "20:00", "08:00", 127

	at := beirut(t, "2026-12-01 15:00")
	if got := s.HoldUntil(at); !got.Equal(at) {
		t.Fatalf("nothing holds at 15:00, got %s", got)
	}

	// Paused until 21:00, which is inside quiet hours: held until 08:00.
	end := beirut(t, "2026-12-01 21:00")
	s.PausedUntil = &end
	if got, want := s.HoldUntil(at), beirut(t, "2026-12-02 08:00"); !got.Equal(want) {
		t.Fatalf("HoldUntil = %s, want %s", got, want)
	}
	if !s.Paused(at) || s.Paused(end) {
		t.Fatal("Paused should hold before the end and not at it")
	}

	// Paused until 17:00: held until 17:00.
	end = beirut(t, "2026-12-01 17:00")
	s.PausedUntil = &end
	if got := s.HoldUntil(at); !got.Equal(end) {
		t.Fatalf("HoldUntil = %s, want %s", got, end)
	}
	// After the pause it is only quiet hours again.
	later := beirut(t, "2026-12-01 18:00")
	if got := s.HoldUntil(later); !got.Equal(later) {
		t.Fatalf("an ended pause still holds: %s", got)
	}
	if got, want := s.PushDue(beirut(t, "2026-12-01 16:00")), end; !got.Equal(want) {
		t.Fatalf("PushDue during a pause = %s, want %s", got, want)
	}
}
