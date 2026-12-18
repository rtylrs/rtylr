package api

import (
	"context"
	"net/http"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/pos/users/internal/domain"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/posoperator"
	"github.com/voxire/onion/internal/platform/tenant"
	posuserv1 "github.com/voxire/voxie/gen/go/pos/user/v1"
)

// verifiedEmployee answers every PIN check with one employee.
type verifiedEmployee struct {
	posUserService
	result domain.VerifiedPOSUser
}

func (v verifiedEmployee) VerifyPIN(context.Context, int64, int64, int64, string) (*domain.VerifiedPOSUser, error) {
	result := v.result
	return &result, nil
}

// ownBusiness resolves the caller's business as the one on their token.
type ownBusiness struct{}

func (ownBusiness) ActiveBusinessOwner(context.Context, int64) (int64, error) { return 1, nil }
func (ownBusiness) UserBusiness(_ context.Context, businessID, _ int64) (int64, error) {
	return businessID, nil
}

func deviceCtx() context.Context {
	return authPkg.WithAuthUser(context.Background(), &authPkg.AuthUser{
		BusinessID: 9,
		UserID:     7,
		EffectiveAccess: &authorization.EffectiveAccess{Apps: []authorization.EffectiveAppAccess{{
			AppID: authorization.AppPOS, Licensed: true, HasAccess: true,
			Permissions:      []string{"pos:orders:view"},
			PermissionScopes: map[string][]authorization.Scope{"pos:orders:view": {{Type: "pos_location", ID: "31"}}},
		}}},
	})
}

// pinRequest signs an employee in at deviceCtx's location.
func pinRequest() *posuserv1.VerifyPOSUserPINRequest {
	locationID, userID := int64(31), int64(21)
	return &posuserv1.VerifyPOSUserPINRequest{LocationId: &locationID, UserId: &userID, Pin: "123456"}
}

func TestVerifyPINReturnsATokenNamingTheEmployeeAndTheDevice(t *testing.T) {
	t.Cleanup(tenant.SetScopeResolver(ownBusiness{}))
	signer, err := posoperator.NewSigner("verify-pin-test-secret-not-real")
	if err != nil {
		t.Fatal(err)
	}
	api := &UserAPI{
		Service:  verifiedEmployee{result: domain.VerifiedPOSUser{UserID: 21, POSUserID: 4, LocationID: 31, DisplayName: "Rana"}},
		Operator: signer,
	}
	response, err := api.VerifyPOSUserPIN(deviceCtx(), pinRequest())
	if err != nil {
		t.Fatalf("verify: %v", err)
	}
	if response.GetOperatorToken() == "" || response.GetOperatorTokenExpiresAt() == "" {
		t.Fatalf("no operator token in %+v", response)
	}
	expiresAt, err := time.Parse(time.RFC3339, response.GetOperatorTokenExpiresAt())
	if err != nil || time.Until(expiresAt) > posoperator.Lifetime || time.Until(expiresAt) < posoperator.Lifetime-time.Minute {
		t.Fatalf("expires at %q (%v), want about %v from now", response.GetOperatorTokenExpiresAt(), err, posoperator.Lifetime)
	}
	identity, err := signer.Verify(response.GetOperatorToken(), time.Time{})
	if err != nil {
		t.Fatalf("token does not verify: %v", err)
	}
	want := posoperator.Identity{BusinessID: 9, LocationID: 31, UserID: 21, POSUserID: 4, DeviceUserID: 7}
	if identity.BusinessID != want.BusinessID || identity.LocationID != want.LocationID || identity.UserID != want.UserID || identity.POSUserID != want.POSUserID || identity.DeviceUserID != want.DeviceUserID {
		t.Fatalf("token names %+v, want %+v", identity, want)
	}
}

// Without a signer, or for a roster row with no hub user, the PIN still
// verifies and simply carries no token.
func TestVerifyPINWithoutATokenStillSignsIn(t *testing.T) {
	t.Cleanup(tenant.SetScopeResolver(ownBusiness{}))
	signer, err := posoperator.NewSigner("verify-pin-test-secret-not-real")
	if err != nil {
		t.Fatal(err)
	}
	for name, api := range map[string]*UserAPI{
		"no signer":      {Service: verifiedEmployee{result: domain.VerifiedPOSUser{UserID: 21, POSUserID: 4, LocationID: 31}}},
		"no hub user id": {Service: verifiedEmployee{result: domain.VerifiedPOSUser{POSUserID: 4, LocationID: 31}}, Operator: signer},
	} {
		t.Run(name, func(t *testing.T) {
			response, err := api.VerifyPOSUserPIN(deviceCtx(), pinRequest())
			if err != nil {
				t.Fatalf("verify: %v", err)
			}
			if response.OperatorToken != nil || response.OperatorTokenExpiresAt != nil {
				t.Fatalf("unexpected token in %+v", response)
			}
		})
	}
}

// countingPIN verifies one employee of business 9 at location 31, and counts
// the checks, since each one that fails uses up an attempt.
type countingPIN struct {
	posUserService
	checks *int
}

func (c countingPIN) VerifyPIN(_ context.Context, businessID, locationID, userID int64, _ string) (*domain.VerifiedPOSUser, error) {
	*c.checks++
	if businessID != 9 || locationID != 31 {
		return nil, domain.ErrInvalidPIN
	}
	return &domain.VerifiedPOSUser{UserID: userID, POSUserID: 4, LocationID: locationID}, nil
}

// A till whose account has no access to a location cannot sign anyone in
// there. It is refused as the Register gate would refuse it, before the PIN is
// looked at, so it uses up none of the employee's attempts.
func TestVerifyPINNeedsTheDeviceAtTheLocation(t *testing.T) {
	t.Cleanup(tenant.SetScopeResolver(ownBusiness{}))
	signer, err := posoperator.NewSigner("verify-pin-test-secret-not-real")
	if err != nil {
		t.Fatal(err)
	}
	at := func(id string) []authorization.Scope { return []authorization.Scope{{Type: "pos_location", ID: id}} }
	for _, tc := range []struct {
		name           string
		businessID     int64
		owner, admin   bool
		scopes         []authorization.Scope
		want, wantSeen int
	}{
		{name: "owner", businessID: 9, owner: true, scopes: at("32"), want: http.StatusOK, wantSeen: 1},
		{name: "admin", businessID: 9, admin: true, scopes: at("32"), want: http.StatusOK, wantSeen: 1},
		{name: "business-wide member", businessID: 9, scopes: []authorization.Scope{}, want: http.StatusOK, wantSeen: 1},
		{name: "member at this location", businessID: 9, scopes: at("31"), want: http.StatusOK, wantSeen: 1},
		{name: "member at another location", businessID: 9, scopes: at("32"), want: http.StatusForbidden},
		{name: "member of another business at another location", businessID: 10, scopes: at("32"), want: http.StatusForbidden},
		{name: "owner of another business", businessID: 10, owner: true, scopes: at("32"), want: http.StatusUnauthorized, wantSeen: 1},
	} {
		t.Run(tc.name, func(t *testing.T) {
			checks := 0
			api := &UserAPI{Service: countingPIN{checks: &checks}, Operator: signer}
			ctx := authPkg.WithAuthUser(context.Background(), &authPkg.AuthUser{
				BusinessID: tc.businessID,
				UserID:     7,
				EffectiveAccess: &authorization.EffectiveAccess{IsOwner: tc.owner, IsAdmin: tc.admin, Apps: []authorization.EffectiveAppAccess{{
					AppID: authorization.AppPOS, Licensed: true, HasAccess: true,
					Permissions:      []string{"pos:orders:view"},
					PermissionScopes: map[string][]authorization.Scope{"pos:orders:view": tc.scopes},
				}}},
			})
			response, err := api.VerifyPOSUserPIN(ctx, pinRequest())
			if checks != tc.wantSeen {
				t.Fatalf("the PIN was checked %d times, want %d", checks, tc.wantSeen)
			}
			if tc.want == http.StatusOK {
				if err != nil || response.GetOperatorToken() == "" {
					t.Fatalf("response %+v, err %v, want a signed PIN sign-in", response, err)
				}
				return
			}
			if posUsersStatus(err) != tc.want || response != nil {
				t.Fatalf("response %+v, err %v, want %d", response, err, tc.want)
			}
			if tc.want == http.StatusForbidden {
				gate := posoperator.RequireDeviceAt(authPkg.DeviceCtx(ctx).User, 31)
				if gate == nil || err.Error() != gate.Error() {
					t.Fatalf("message %v, want the gate's %v", err, gate)
				}
			}
		})
	}
}
