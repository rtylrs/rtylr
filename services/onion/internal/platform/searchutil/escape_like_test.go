package searchutil

import "testing"

func TestEscapeLikeMatchesLiterally(t *testing.T) {
	cases := map[string]string{
		"milk":    "milk",
		"50%":     `50\%`,
		"a_b":     `a\_b`,
		`back\sl`: `back\\sl`,
		`%_\`:     `\%\_\\`,
		"حليب":    "حليب",
		"":        "",
	}
	for in, want := range cases {
		if got := EscapeLike(in); got != want {
			t.Errorf("EscapeLike(%q) = %q, want %q", in, got, want)
		}
	}
}
