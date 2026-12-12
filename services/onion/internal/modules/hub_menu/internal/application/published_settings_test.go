package application

import "testing"

func TestExtractPaymentRedirectURL(t *testing.T) {
	cfg := `{"payment":{"mode":"redirect","redirectUrl":"https://pay.example.com/checkout"}}`
	if got := extractPaymentRedirectURL(cfg); got != "https://pay.example.com/checkout" {
		t.Fatalf("expected redirect URL, got %q", got)
	}

	posCfg := `{"payment":{"mode":"pos","redirectUrl":"https://pay.example.com/checkout"}}`
	if got := extractPaymentRedirectURL(posCfg); got != "" {
		t.Fatalf("expected empty URL in pos mode, got %q", got)
	}

	badScheme := `{"payment":{"mode":"redirect","redirectUrl":"javascript:alert(1)"}}`
	if got := extractPaymentRedirectURL(badScheme); got != "" {
		t.Fatalf("expected empty URL for javascript scheme, got %q", got)
	}
}

// Loyalty stamps, CRM capture and ordering stay on unless the published config
// turns them off; the reviews page stays off unless it turns it on.
func TestPublishedSwitchDefaults(t *testing.T) {
	readers := []struct {
		name   string
		read   func(string) bool
		off    string
		on     string
		absent bool
	}{
		{"loyalty stamps", isLoyaltyStampsEnabled, `{"features":{"enableLoyaltyStamps":false}}`, `{"features":{"enableLoyaltyStamps":true}}`, true},
		{"CRM capture", isCRMCaptureEnabled, `{"features":{"enableCrmCapture":false}}`, `{"features":{"enableCrmCapture":true}}`, true},
		{"ordering", isOrderingEnabled, `{"features":{"enableOrdering":false}}`, `{"features":{"enableOrdering":true}}`, true},
		{"reviews page", isReviewsPageEnabled, `{"pages":{"reviews":false}}`, `{"pages":{"reviews":true}}`, false},
	}
	for _, r := range readers {
		for _, cfg := range []string{"", "   ", "{not json", `{}`, `{"features":{},"pages":{}}`} {
			if got := r.read(cfg); got != r.absent {
				t.Errorf("%s with %q = %v, want the default %v", r.name, cfg, got, r.absent)
			}
		}
		if r.read(r.off) {
			t.Errorf("%s stayed on when the config turns it off", r.name)
		}
		if !r.read(r.on) {
			t.Errorf("%s stayed off when the config turns it on", r.name)
		}
	}
}
