package api

import (
	"context"
	"net/http"
	"testing"

	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/tenant"
	hubcurrencyv1 "github.com/voxire/voxie/gen/go/hub/currency/v1"
)

// posStaff is a member who holds only the given POS permissions, at every
// location.
func posStaff(permissions ...string) context.Context {
	scopes := make(map[string][]authorization.Scope, len(permissions))
	for _, p := range permissions {
		scopes[p] = []authorization.Scope{}
	}
	return posStaffScoped(scopes, permissions...)
}

func posStaffScoped(scopes map[string][]authorization.Scope, permissions ...string) context.Context {
	return authPkg.WithAuthUser(context.Background(), &authPkg.AuthUser{
		UserID:     7,
		BusinessID: 9,
		EffectiveAccess: &authorization.EffectiveAccess{Apps: []authorization.EffectiveAppAccess{{
			AppID:            authorization.AppPOS,
			Licensed:         true,
			HasAccess:        true,
			Permissions:      permissions,
			PermissionScopes: scopes,
		}}},
	})
}

func TestAManagerOfOneLocationCannotChangeTheBusinessRate(t *testing.T) {
	t.Cleanup(tenant.SetScopeResolver(ownBusiness{}))
	store := &recordingStore{}
	api := newAPI(store)
	ctx := posStaffScoped(map[string][]authorization.Scope{
		RateOverridePermission: {{Type: "pos_location", ID: "3"}},
	}, RateOverridePermission)

	if _, err := api.SetExchangeRate(ctx, &hubcurrencyv1.SetExchangeRateRequest{Code: "LBP", Rate: "90000"}); status(err) != http.StatusForbidden {
		t.Fatalf("set: got %v, want forbidden", err)
	}
	if _, err := api.ClearExchangeRate(ctx, &hubcurrencyv1.ClearExchangeRateRequest{Code: "LBP"}); status(err) != http.StatusForbidden {
		t.Fatalf("clear: got %v, want forbidden", err)
	}
	if len(store.writes) != 0 {
		t.Fatalf("a manager of one location changed a rate: %v", store.writes)
	}
}

func TestACashierCannotOverrideARate(t *testing.T) {
	t.Cleanup(tenant.SetScopeResolver(ownBusiness{}))
	store := &recordingStore{}
	api := newAPI(store)
	ctx := posStaff("pos:register:use", "pos:cash:drop")

	if _, err := api.SetExchangeRate(ctx, &hubcurrencyv1.SetExchangeRateRequest{Code: "LBP", Rate: "90000"}); status(err) != http.StatusForbidden {
		t.Fatalf("set: got %v, want forbidden", err)
	}
	if _, err := api.ClearExchangeRate(ctx, &hubcurrencyv1.ClearExchangeRateRequest{Code: "LBP"}); status(err) != http.StatusForbidden {
		t.Fatalf("clear: got %v, want forbidden", err)
	}
	if len(store.writes) != 0 {
		t.Fatalf("a cashier changed a rate: %v", store.writes)
	}
}

func TestAPOSManagerOrADashSettingsManagerOverridesTheirOwnBusinessRate(t *testing.T) {
	t.Cleanup(tenant.SetScopeResolver(ownBusiness{}))
	for name, ctx := range map[string]context.Context{
		"POS manager":   posStaff(RateOverridePermission),
		"Dash settings": member(ManagePermission),
	} {
		store := &recordingStore{}
		api := newAPI(store)
		got, err := api.SetExchangeRate(ctx, &hubcurrencyv1.SetExchangeRateRequest{Code: "lbp", Rate: "90000.00"})
		if err != nil {
			t.Fatalf("%s: %v", name, err)
		}
		r := got.GetRate()
		if r.GetCode() != "LBP" || r.GetRate() != "90000" || r.GetSource() != "manual" || r.GetAutoRate() != "89500" || r.GetRateAt() == "" {
			t.Fatalf("%s: got %+v", name, r)
		}
		cleared, err := api.ClearExchangeRate(ctx, &hubcurrencyv1.ClearExchangeRateRequest{Code: "LBP"})
		if err != nil {
			t.Fatalf("%s clear: %v", name, err)
		}
		if cleared.GetRate().GetSource() != "auto" || cleared.GetRate().GetRate() != "89500" {
			t.Fatalf("%s cleared: %+v", name, cleared.GetRate())
		}
		for _, b := range store.businesses {
			if b != 9 {
				t.Fatalf("%s wrote to business %d", name, b)
			}
		}
	}
}

func TestRateRequestsAreCheckedBeforeAnythingElse(t *testing.T) {
	t.Cleanup(tenant.SetScopeResolver(ownBusiness{}))
	store := &recordingStore{}
	api := newAPI(store)
	ctx := member(ManagePermission)

	for _, rate := range []string{"", "-5", "1e5", "1,5", "1.12345678901"} {
		if _, err := api.SetExchangeRate(ctx, &hubcurrencyv1.SetExchangeRateRequest{Code: "LBP", Rate: rate}); status(err) != http.StatusBadRequest {
			t.Fatalf("%q: got %v, want bad request", rate, err)
		}
	}
	if _, err := api.SetExchangeRate(ctx, &hubcurrencyv1.SetExchangeRateRequest{Code: "LBP", Rate: "0"}); status(err) != http.StatusBadRequest {
		t.Fatalf("zero: got %v, want bad request", err)
	}
	if _, err := api.SetExchangeRate(ctx, &hubcurrencyv1.SetExchangeRateRequest{Code: "USD", Rate: "1"}); status(err) != http.StatusBadRequest {
		t.Fatalf("base: got %v, want bad request", err)
	}
	if _, err := api.SetExchangeRate(ctx, &hubcurrencyv1.SetExchangeRateRequest{Code: "EUR", Rate: "0.9"}); status(err) != http.StatusNotFound {
		t.Fatalf("not accepted: got %v, want not found", err)
	}
	if len(store.writes) != 0 {
		t.Fatalf("stored %v", store.writes)
	}
}

func TestAnyMemberReadsTheRatesAndTheirChanges(t *testing.T) {
	t.Cleanup(tenant.SetScopeResolver(ownBusiness{}))
	store := &recordingStore{}
	api := newAPI(store)
	ctx := member()

	got, err := api.ListExchangeRates(ctx, &hubcurrencyv1.ListExchangeRatesRequest{})
	if err != nil {
		t.Fatal(err)
	}
	if got.GetBaseCurrency() != "USD" || len(got.GetRates()) != 1 || got.GetRates()[0].GetRate() != "89500" || got.GetRates()[0].GetSource() != "auto" {
		t.Fatalf("got %+v", got)
	}
	if _, err := api.ListExchangeRateChanges(ctx, &hubcurrencyv1.ListExchangeRateChangesRequest{Code: "LBP"}); err != nil {
		t.Fatal(err)
	}
	for _, b := range store.businesses {
		if b != 9 {
			t.Fatalf("read business %d", b)
		}
	}
}
