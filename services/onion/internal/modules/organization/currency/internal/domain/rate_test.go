package domain

import (
	"errors"
	"testing"
	"time"
)

func TestParseRateKeepsEveryDigitInCanonicalForm(t *testing.T) {
	cases := map[string]string{
		"89500":            "89500",
		"089500.50":        "89500.5",
		" 0.3075 ":         "0.3075",
		"1.0000000000":     "1",
		"0.0000000001":     "0.0000000001",
		"12345678901234.5": "12345678901234.5",
	}
	for in, want := range cases {
		got, err := ParseRate(in)
		if err != nil || got != want {
			t.Fatalf("%q: got %q %v, want %q", in, got, err, want)
		}
	}
}

func TestParseRateRefusesWhatIsNotAPositiveRate(t *testing.T) {
	for _, in := range []string{"", "0", "0.0", "-1", "1e5", "1.", ".5", "1.2.3", "abc", "1,5", "123456789012345", "1.00000000001"} {
		if got, err := ParseRate(in); !errors.Is(err, ErrInvalidRate) {
			t.Fatalf("%q: got %q %v, want ErrInvalidRate", in, got, err)
		}
	}
}

func TestTheOverrideWinsUntilCleared(t *testing.T) {
	autoAt := time.Date(2026, 12, 14, 6, 0, 0, 0, time.UTC)
	manualAt := autoAt.Add(time.Hour)
	r := ExchangeRate{AutoRate: "89500", AutoRateAt: autoAt, ManualRate: "90000", ManualRateAt: manualAt}
	if rate, source, at := r.InUse(); rate != "90000" || source != SourceManual || !at.Equal(manualAt) {
		t.Fatalf("with override: %s %s %v", rate, source, at)
	}
	r.ManualRate = ""
	if rate, source, at := r.InUse(); rate != "89500" || source != SourceAuto || !at.Equal(autoAt) {
		t.Fatalf("automatic: %s %s %v", rate, source, at)
	}
	r.AutoRate = ""
	if rate, source, _ := r.InUse(); rate != "" || source != SourceNone {
		t.Fatalf("none: %s %s", rate, source)
	}
}

func TestRoundRateKeepsTenDecimalsFromWhateverTheSourcePublishes(t *testing.T) {
	cases := map[string]string{
		"89500":           "89500",
		"0.307531":        "0.307531",
		"1.117318435e-05": "0.0000111732",
		"0.12345678905":   "0.1234567891",
		"3.75":            "3.75",
	}
	for in, want := range cases {
		got, err := RoundRate(in)
		if err != nil || got != want {
			t.Fatalf("%q: got %q %v, want %q", in, got, err, want)
		}
	}
	for _, in := range []string{"", "0", "-3", "abc", "0.00000000001", "1e20"} {
		if got, err := RoundRate(in); !errors.Is(err, ErrInvalidRate) {
			t.Fatalf("%q: got %q %v, want ErrInvalidRate", in, got, err)
		}
	}
}

func TestRoundRateRefusesAnOversizedPublishedRateBeforeParsingIt(t *testing.T) {
	for _, in := range []string{"1e-999999999", "1e+999999999", "1e-9999999", "1e-999", "1E999999999", "1e21", "1e-21", "1.0000000000000000000000000000001", "1e5x"} {
		if got, err := RoundRate(in); !errors.Is(err, ErrInvalidRate) {
			t.Fatalf("%q: got %q %v, want ErrInvalidRate", in, got, err)
		}
	}
	if got, err := RoundRate("1.5e+3"); err != nil || got != "1500" {
		t.Fatalf("a bounded exponent: got %q %v", got, err)
	}
}
