package application

import (
	"encoding/json"
	"strings"
)

// The published menu config is the business's own layout document; the
// server stores it as text and reads only these switches from it. Each
// reader keeps its default when the config is empty, unreadable or silent.

// isLoyaltyStampsEnabled reports whether a published profile config enables digital stamp cards.
func isLoyaltyStampsEnabled(configJSON string) bool {
	if strings.TrimSpace(configJSON) == "" {
		return true
	}
	var parsed struct {
		Features struct {
			EnableLoyaltyStamps *bool `json:"enableLoyaltyStamps"`
		} `json:"features"`
	}
	if err := json.Unmarshal([]byte(configJSON), &parsed); err != nil {
		return true
	}
	if parsed.Features.EnableLoyaltyStamps == nil {
		return true
	}
	return *parsed.Features.EnableLoyaltyStamps
}

// isCRMCaptureEnabled reports whether a published profile enables optional CRM guest capture.
func isCRMCaptureEnabled(configJSON string) bool {
	if strings.TrimSpace(configJSON) == "" {
		return true
	}
	var parsed struct {
		Features struct {
			EnableCrmCapture *bool `json:"enableCrmCapture"`
		} `json:"features"`
	}
	if err := json.Unmarshal([]byte(configJSON), &parsed); err != nil {
		return true
	}
	if parsed.Features.EnableCrmCapture == nil {
		return true
	}
	return *parsed.Features.EnableCrmCapture
}

// isOrderingEnabled reports whether a published profile enables customer ordering.
func isOrderingEnabled(configJSON string) bool {
	if strings.TrimSpace(configJSON) == "" {
		return true
	}
	var parsed struct {
		Features struct {
			EnableOrdering *bool `json:"enableOrdering"`
		} `json:"features"`
	}
	if err := json.Unmarshal([]byte(configJSON), &parsed); err != nil {
		return true
	}
	if parsed.Features.EnableOrdering == nil {
		return true
	}
	return *parsed.Features.EnableOrdering
}

// isReviewsPageEnabled reports whether a published profile explicitly enables the Reviews page.
func isReviewsPageEnabled(configJSON string) bool {
	if strings.TrimSpace(configJSON) == "" {
		return false
	}
	var parsed struct {
		Pages struct {
			Reviews *bool `json:"reviews"`
		} `json:"pages"`
	}
	if err := json.Unmarshal([]byte(configJSON), &parsed); err != nil {
		return false
	}
	return parsed.Pages.Reviews != nil && *parsed.Pages.Reviews
}

// extractPaymentRedirectURL parses the optional third-party payment redirect URL
// from a published profile's config JSON when payment.mode == "redirect".
func extractPaymentRedirectURL(configJSON string) string {
	if strings.TrimSpace(configJSON) == "" {
		return ""
	}
	var parsed struct {
		Payment struct {
			Mode        string `json:"mode"`
			RedirectURL string `json:"redirectUrl"`
		} `json:"payment"`
	}
	if err := json.Unmarshal([]byte(configJSON), &parsed); err != nil {
		return ""
	}
	if !strings.EqualFold(strings.TrimSpace(parsed.Payment.Mode), "redirect") {
		return ""
	}
	u := strings.TrimSpace(parsed.Payment.RedirectURL)
	if !strings.HasPrefix(u, "https://") && !strings.HasPrefix(u, "http://") {
		return ""
	}
	return u
}
