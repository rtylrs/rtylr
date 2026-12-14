package api

import (
	"context"
	"errors"
	"net/http"
	"testing"

	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	hubcurrencyv1 "github.com/voxire/voxie/gen/go/hub/currency/v1"
)

func status(err error) int {
	var httpErr *onekiterrors.Error
	if errors.As(err, &httpErr) {
		return int(httpErr.GetStatusCode())
	}
	return 0
}

// A nil service panics if a request ever gets past the permission check.
func TestChangingCurrenciesNeedsTheBusinessSettingsPermission(t *testing.T) {
	user := &authPkg.AuthUser{
		UserID:     7,
		BusinessID: 9,
		EffectiveAccess: &authorization.EffectiveAccess{Apps: []authorization.EffectiveAppAccess{{
			AppID:       authorization.AppHub,
			Licensed:    true,
			HasAccess:   true,
			Permissions: []string{"hub:business:settings:view", "hub:dashboard:view"},
		}, {
			AppID:       authorization.AppPOS,
			Licensed:    true,
			HasAccess:   true,
			Permissions: []string{"pos:register:use", "pos:cash:approve"},
		}}},
	}
	ctx := authPkg.WithAuthUser(context.Background(), user)
	api := NewCurrencyAPI(nil)

	if _, err := api.AddCurrency(ctx, &hubcurrencyv1.AddCurrencyRequest{Code: "EUR"}); status(err) != http.StatusForbidden {
		t.Fatalf("add: got %v, want forbidden", err)
	}
	if _, err := api.RemoveCurrency(ctx, &hubcurrencyv1.RemoveCurrencyRequest{Code: "EUR"}); status(err) != http.StatusForbidden {
		t.Fatalf("remove: got %v, want forbidden", err)
	}
}

func TestEveryCallNeedsASignedInUser(t *testing.T) {
	api := NewCurrencyAPI(nil)
	ctx := context.Background()

	if _, err := api.ListCurrencies(ctx, &hubcurrencyv1.ListCurrenciesRequest{}); status(err) != http.StatusForbidden {
		t.Fatalf("list: got %v, want forbidden", err)
	}
	if _, err := api.AddCurrency(ctx, &hubcurrencyv1.AddCurrencyRequest{Code: "EUR"}); status(err) != http.StatusForbidden {
		t.Fatalf("add: got %v, want forbidden", err)
	}
}

func TestAMalformedCodeIsRefusedBeforeAnythingElse(t *testing.T) {
	api := NewCurrencyAPI(nil)
	for _, code := range []string{"", "EU", "EURO", "E1R"} {
		if _, err := api.AddCurrency(context.Background(), &hubcurrencyv1.AddCurrencyRequest{Code: code}); status(err) != http.StatusBadRequest {
			t.Fatalf("%q: got %v, want bad request", code, err)
		}
	}
}
