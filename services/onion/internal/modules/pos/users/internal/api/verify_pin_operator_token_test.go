package api

import (
	"context"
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
	response, err := api.VerifyPOSUserPIN(deviceCtx(), &posuserv1.VerifyPOSUserPINRequest{})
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
			response, err := api.VerifyPOSUserPIN(deviceCtx(), &posuserv1.VerifyPOSUserPINRequest{})
			if err != nil {
				t.Fatalf("verify: %v", err)
			}
			if response.OperatorToken != nil || response.OperatorTokenExpiresAt != nil {
				t.Fatalf("unexpected token in %+v", response)
			}
		})
	}
}
