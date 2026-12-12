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
