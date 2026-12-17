package stringutils

import (
	"strings"
	"testing"
)

func TestQuote(t *testing.T) {
	for text, want := range map[string]string{
		"Call the plumber":      `"Call the plumber"`,
		"O'Brien's order":       `"O'Brien's order"`,
		`C:\plans\`:             `"C:\plans\"`,
		`12" pipe`:              `«12" pipe»`,
		`Say "hi" \ wave`:       `«Say "hi" \ wave»`,
		"The “Old Town” sign":   `«The “Old Town” sign»`,
		"Appeler « Chez Nous »": `«Appeler " Chez Nous "»`,
		`a», "b`:                `«a", "b»`,
		"two ''marks''":         `«two ''marks''»`,
		"فاتورة المورد":         `"فاتورة المورد"`,
		" one\n\ttwo\x00three ": `"one two three"`,
		"a\u202eb\u2069c":       `"abc"`,
		"":                      `""`,
	} {
		if got := Quote(text, 80); got != want {
			t.Errorf("Quote(%q) = %s, want %s", text, got, want)
		}
	}
	if got, want := Quote(strings.Repeat("ب", 90), 80), `"`+strings.Repeat("ب", 80)+`..."`; got != want {
		t.Errorf("long text = %s", got)
	}
	// The marks around the text say where it ends, also when the text was cut.
	if got, want := Quote(strings.Repeat("a", 80)+`"`, 80), `"`+strings.Repeat("a", 80)+`..."`; got != want {
		t.Errorf("cut before the mark = %s", got)
	}
}

// Whatever the text holds, the closing mark is in it only once, at the end.
func FuzzQuoteClosesOnce(f *testing.F) {
	for _, seed := range []string{`"`, `«`, `»`, `a" b » c`, `\"`, "＂„‟”"} {
		f.Add(seed)
	}
	f.Fuzz(func(t *testing.T, text string) {
		got := Quote(text, 80)
		closing := `"`
		if strings.HasPrefix(got, "«") {
			closing = "»"
		}
		body := strings.TrimPrefix(strings.TrimPrefix(got, "«"), `"`)
		if strings.Index(body, closing) != len(body)-len(closing) {
			t.Errorf("Quote(%q) = %s closes early", text, got)
		}
	})
}
