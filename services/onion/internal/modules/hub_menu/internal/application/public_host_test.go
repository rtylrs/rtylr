package application

import "testing"

// Every spelling of a host must share the cache key a domain change clears.
func TestNormalizePublicHostGivesOneSpellingPerHost(t *testing.T) {
	for _, host := range []string{"menu.example.com", "Menu.Example.com", " menu.example.com ", "menu.example.com.", "MENU.example.com.:443", "menu.example.com:8080"} {
		if got := normalizePublicHost(host); got != "menu.example.com" {
			t.Errorf("normalizePublicHost(%q) = %q, want %q", host, got, "menu.example.com")
		}
	}
}
