package api

import (
	"context"
	"errors"
	"net/http"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/organization/currency/internal/application"
	"github.com/voxire/onion/internal/modules/organization/currency/internal/domain"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/platform/tenant"
	hubcurrencyv1 "github.com/voxire/voxie/gen/go/hub/currency/v1"
)

func status(err error) int {
	var httpErr *onekiterrors.Error
	if errors.As(err, &httpErr) {
		return int(httpErr.GetStatusCode())
	}
	return 0
}

// ownBusiness resolves every caller to the business on their token, so a test
// refusal can only come from the permission check.
type ownBusiness struct{}

func (ownBusiness) ActiveBusinessOwner(context.Context, int64) (int64, error) { return 1, nil }
func (ownBusiness) UserBusiness(_ context.Context, businessID, _ int64) (int64, error) {
	return businessID, nil
}

type recordingStore struct {
	writes     []string
	businesses []int64
}

func (r *recordingStore) List(_ context.Context, businessID int64) ([]domain.AcceptedCurrency, error) {
	r.businesses = append(r.businesses, businessID)
	return []domain.AcceptedCurrency{{Code: "LBP", MinorUnits: 2}}, nil
}

func (r *recordingStore) Accept(_ context.Context, businessID, _ int64, c domain.AcceptedCurrency) (domain.AcceptedCurrency, error) {
	r.writes = append(r.writes, "add "+c.Code)
	r.businesses = append(r.businesses, businessID)
	return c, nil
}

func (r *recordingStore) Remove(_ context.Context, businessID, _ int64, code string) error {
	r.businesses = append(r.businesses, businessID)
	if code != "LBP" {
		return domain.ErrNotAccepted
	}
	r.writes = append(r.writes, "remove "+code)
	return nil
}

func (r *recordingStore) Rates(_ context.Context, businessID int64) (map[string]domain.ExchangeRate, error) {
	r.businesses = append(r.businesses, businessID)
	return map[string]domain.ExchangeRate{"LBP": {Code: "LBP", AutoRate: "89500"}}, nil
}

func (r *recordingStore) SetManualRate(_ context.Context, businessID, _ int64, code, rate string) (domain.ExchangeRate, error) {
	r.writes = append(r.writes, "rate "+code+"="+rate)
	r.businesses = append(r.businesses, businessID)
	return domain.ExchangeRate{Code: code, AutoRate: "89500", ManualRate: rate, ManualRateAt: time.Date(2026, 12, 14, 8, 0, 0, 0, time.UTC)}, nil
}

func (r *recordingStore) ClearManualRate(_ context.Context, businessID, _ int64, code string) (domain.ExchangeRate, error) {
	r.writes = append(r.writes, "clear "+code)
	r.businesses = append(r.businesses, businessID)
	return domain.ExchangeRate{Code: code, AutoRate: "89500"}, nil
}

func (r *recordingStore) RateChanges(_ context.Context, businessID int64, _ string, _ int64, _ int) ([]domain.RateChange, error) {
	r.businesses = append(r.businesses, businessID)
	return nil, nil
}

func newAPI(store *recordingStore) *CurrencyAPI {
	return NewCurrencyAPI(application.NewService(store, func(context.Context, int64) (string, error) { return "USD", nil }))
}

// member is a staff member who is neither owner nor admin. Dash permissions
// sit apart from app access, as the resolver builds them.
func member(dashPermissions ...string) context.Context {
	user := &authPkg.AuthUser{
		UserID:     7,
		BusinessID: 9,
		EffectiveAccess: &authorization.EffectiveAccess{DashPermissions: dashPermissions, Apps: []authorization.EffectiveAppAccess{{
			AppID:       authorization.AppPOS,
			Licensed:    true,
			HasAccess:   true,
			Permissions: []string{"pos:register:use", "pos:cash:approve"},
		}}},
	}
	return authPkg.WithAuthUser(context.Background(), user)
}

func TestChangingCurrenciesNeedsTheBusinessSettingsPermission(t *testing.T) {
	t.Cleanup(tenant.SetScopeResolver(ownBusiness{}))
	store := &recordingStore{}
	api := newAPI(store)
	ctx := member("hub:business:settings:view", "hub:dashboard:view")

	if _, err := api.AddCurrency(ctx, &hubcurrencyv1.AddCurrencyRequest{Code: "EUR"}); status(err) != http.StatusForbidden {
		t.Fatalf("add: got %v, want forbidden", err)
	}
	if _, err := api.RemoveCurrency(ctx, &hubcurrencyv1.RemoveCurrencyRequest{Code: "LBP"}); status(err) != http.StatusForbidden {
		t.Fatalf("remove: got %v, want forbidden", err)
	}
	if len(store.writes) != 0 {
		t.Fatalf("a member without the permission changed currencies: %v", store.writes)
	}
}

func TestTheSettingsPermissionChangesTheCallersOwnBusiness(t *testing.T) {
	t.Cleanup(tenant.SetScopeResolver(ownBusiness{}))
	store := &recordingStore{}
	api := newAPI(store)
	ctx := member(ManagePermission)

	added, err := api.AddCurrency(ctx, &hubcurrencyv1.AddCurrencyRequest{Code: "kwd"})
	if err != nil {
		t.Fatal(err)
	}
	if added.GetCurrency().GetCode() != "KWD" || added.GetCurrency().GetMinorUnits() != 3 {
		t.Fatalf("added %+v", added.GetCurrency())
	}
	if _, err := api.RemoveCurrency(ctx, &hubcurrencyv1.RemoveCurrencyRequest{Code: "LBP"}); err != nil {
		t.Fatal(err)
	}
	if _, err := api.RemoveCurrency(ctx, &hubcurrencyv1.RemoveCurrencyRequest{Code: "usd"}); status(err) != http.StatusBadRequest {
		t.Fatalf("removing the base: got %v, want bad request", err)
	}
	if _, err := api.RemoveCurrency(ctx, &hubcurrencyv1.RemoveCurrencyRequest{Code: "EUR"}); status(err) != http.StatusNotFound {
		t.Fatalf("removing one not accepted: got %v, want not found", err)
	}
	for _, b := range store.businesses {
		if b != 9 {
			t.Fatalf("wrote to business %d, want the caller's 9", b)
		}
	}
	if len(store.writes) != 2 {
		t.Fatalf("writes %v", store.writes)
	}
}

// An owner's access lists no Hub app when the business subscribes to none,
// as for most businesses; Dash permissions must still apply.
func TestAnOwnerManagesCurrenciesWithoutAHubSubscription(t *testing.T) {
	t.Cleanup(tenant.SetScopeResolver(ownBusiness{}))
	store := &recordingStore{}
	api := newAPI(store)
	owner := authPkg.WithAuthUser(context.Background(), &authPkg.AuthUser{
		UserID:          7,
		BusinessID:      9,
		EffectiveAccess: &authorization.EffectiveAccess{IsOwner: true, SubscribedApps: []authorization.AppID{authorization.AppPOS}},
	})

	if _, err := api.AddCurrency(owner, &hubcurrencyv1.AddCurrencyRequest{Code: "LBP"}); err != nil {
		t.Fatalf("owner add: %v", err)
	}
	if len(store.writes) != 1 {
		t.Fatalf("writes %v", store.writes)
	}
}

func TestAnyMemberCanListTheCurrencies(t *testing.T) {
	t.Cleanup(tenant.SetScopeResolver(ownBusiness{}))
	store := &recordingStore{}
	api := newAPI(store)

	got, err := api.ListCurrencies(member(), &hubcurrencyv1.ListCurrenciesRequest{})
	if err != nil {
		t.Fatal(err)
	}
	list := got.GetCurrencies()
	if len(list) != 2 || list[0].GetCode() != "USD" || !list[0].GetIsBase() || list[1].GetCode() != "LBP" {
		t.Fatalf("got %+v", list)
	}
	if len(store.businesses) != 1 || store.businesses[0] != 9 {
		t.Fatalf("read businesses %v, want only 9", store.businesses)
	}
}

func TestAnyMemberSeesTheCurrenciesTheAPIAccepts(t *testing.T) {
	t.Cleanup(tenant.SetScopeResolver(ownBusiness{}))
	store := &recordingStore{}
	api := newAPI(store)

	got, err := api.ListSupportedCurrencies(member(), &hubcurrencyv1.ListSupportedCurrenciesRequest{})
	if err != nil {
		t.Fatal(err)
	}
	units := map[string]int32{}
	for _, c := range got.GetCurrencies() {
		units[c.GetCode()] = c.GetMinorUnits()
	}
	for _, code := range []string{"LBP", "KWD", "JPY"} {
		if _, ok := units[code]; !ok {
			t.Fatalf("%s is missing from the supported currencies", code)
		}
	}
	if units["LBP"] != 2 || units["KWD"] != 3 || units["JPY"] != 0 {
		t.Fatalf("got LBP %d, KWD %d, JPY %d", units["LBP"], units["KWD"], units["JPY"])
	}
	for _, refused := range []string{"XAU", "XXX", "XTS", "XDR"} {
		if _, ok := units[refused]; ok {
			t.Fatalf("%s is offered, but AddCurrency refuses it", refused)
		}
	}
	if _, err := api.ListSupportedCurrencies(context.Background(), &hubcurrencyv1.ListSupportedCurrenciesRequest{}); status(err) != http.StatusForbidden {
		t.Fatalf("signed out: got %v, want forbidden", err)
	}
}

func TestEveryCallNeedsASignedInUser(t *testing.T) {
	t.Cleanup(tenant.SetScopeResolver(ownBusiness{}))
	store := &recordingStore{}
	api := newAPI(store)
	ctx := context.Background()

	if _, err := api.ListCurrencies(ctx, &hubcurrencyv1.ListCurrenciesRequest{}); status(err) != http.StatusForbidden {
		t.Fatalf("list: got %v, want forbidden", err)
	}
	if _, err := api.AddCurrency(ctx, &hubcurrencyv1.AddCurrencyRequest{Code: "EUR"}); status(err) != http.StatusForbidden {
		t.Fatalf("add: got %v, want forbidden", err)
	}
	if len(store.businesses) != 0 {
		t.Fatal("the store was reached")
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
