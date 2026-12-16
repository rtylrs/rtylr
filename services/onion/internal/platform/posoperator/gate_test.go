package posoperator

import (
	"context"
	"errors"
	"net/http"
	"strconv"
	"testing"
	"time"

	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/tenant"
)

const (
	gateBusinessID   int64 = 41
	gateLocationID   int64 = 301
	gateDeviceUserID int64 = 900
	gateCashierID    int64 = 77
	gateCashierRowID int64 = 5
	gateViewerID     int64 = 78
	gateViewerRowID  int64 = 6
)

// gateResolver puts every caller in gateBusinessID, as Organization would for
// a member of that business.
type gateResolver struct{}

func (gateResolver) ActiveBusinessOwner(context.Context, int64) (int64, error) {
	return gateBusinessID, nil
}

func (gateResolver) UserBusiness(context.Context, int64, int64) (int64, error) {
	return gateBusinessID, nil
}

// gateAccess grants each user its permissions at gateLocationID.
type gateAccess map[int64][]string

func (g gateAccess) GetEffectiveAccess(_ context.Context, _ int64, userID int64) (*authorization.EffectiveAccess, error) {
	permissions, ok := g[userID]
	if !ok {
		return nil, errors.New("not a member")
	}
	return locationAccess(permissions...), nil
}

func (gateAccess) GetProvisioningStatusForBusiness(context.Context, int64, int64) (*authorization.ProvisioningStatus, error) {
	return nil, nil
}

func locationAccess(permissions ...string) *authorization.EffectiveAccess {
	scopes := make(map[string][]authorization.Scope, len(permissions))
	for _, p := range permissions {
		scopes[p] = []authorization.Scope{{Type: "pos_location", ID: strconv.FormatInt(gateLocationID, 10)}}
	}
	return &authorization.EffectiveAccess{Apps: []authorization.EffectiveAppAccess{{
		AppID: authorization.AppPOS, Licensed: true, HasAccess: true, Permissions: permissions, PermissionScopes: scopes,
	}}}
}

func gateDevice(permissions ...string) *authPkg.AuthUser {
	return &authPkg.AuthUser{UserID: gateDeviceUserID, BusinessID: gateBusinessID, EffectiveAccess: locationAccess(permissions...)}
}

func newTestGate(t *testing.T) (*Gate, *Signer) {
	t.Helper()
	t.Cleanup(tenant.SetScopeResolver(gateResolver{}))
	signer, err := NewSigner("gate-test-secret-not-real")
	if err != nil {
		t.Fatal(err)
	}
	access := gateAccess{gateCashierID: {RegisterPermission}, gateViewerID: {"pos:orders:view"}}
	roster := func(_ context.Context, _, _, userID, posUserID int64) (bool, error) {
		return (userID == gateCashierID && posUserID == gateCashierRowID) || (userID == gateViewerID && posUserID == gateViewerRowID), nil
	}
	return NewGate(signer, access, roster), signer
}

func issueGateToken(t *testing.T, signer *Signer, userID, posUserID, locationID int64) string {
	t.Helper()
	return issueGateTokenFor(t, signer, gateBusinessID, userID, posUserID, locationID)
}

func issueGateTokenFor(t *testing.T, signer *Signer, businessID, userID, posUserID, locationID int64) string {
	t.Helper()
	token, _, err := signer.Issue(Identity{BusinessID: businessID, LocationID: locationID, UserID: userID, POSUserID: posUserID, DeviceUserID: gateDeviceUserID})
	if err != nil {
		t.Fatal(err)
	}
	return token
}

func statusOf(err error) int {
	var coded interface{ HTTPStatusCode() int }
	if errors.As(err, &coded) {
		return coded.HTTPStatusCode()
	}
	if err != nil {
		return -1
	}
	return http.StatusOK
}

// TestAuthorizeReadChecksThePINEmployee covers a Register read: the PIN
// employee's own access decides, whatever the device account holds.
func TestAuthorizeReadChecksThePINEmployee(t *testing.T) {
	gate, signer := newTestGate(t)
	cases := []struct {
		name       string
		device     *authPkg.AuthUser
		token      string
		locationID int64
		wantStatus int
		wantActor  int64
	}{
		{name: "PIN cashier on a till that lacks the permission", device: gateDevice("pos:orders:view"), token: issueGateToken(t, signer, gateCashierID, gateCashierRowID, gateLocationID), locationID: gateLocationID, wantStatus: http.StatusOK, wantActor: gateCashierID},
		{name: "PIN employee without the permission on a till that has it", device: gateDevice(RegisterPermission), token: issueGateToken(t, signer, gateViewerID, gateViewerRowID, gateLocationID), locationID: gateLocationID, wantStatus: http.StatusForbidden},
		{name: "token for another location", device: gateDevice(), token: issueGateToken(t, signer, gateCashierID, gateCashierRowID, gateLocationID+1), locationID: gateLocationID, wantStatus: http.StatusForbidden},
		{name: "token from another business", device: gateDevice(RegisterPermission), token: issueGateTokenFor(t, signer, gateBusinessID+1, gateCashierID, gateCashierRowID, gateLocationID), locationID: gateLocationID, wantStatus: http.StatusUnauthorized},
		{name: "forged token", device: gateDevice(RegisterPermission), token: "not.a.token", locationID: gateLocationID, wantStatus: http.StatusUnauthorized},
		{name: "no token, till holds the permission", device: gateDevice(RegisterPermission), locationID: gateLocationID, wantStatus: http.StatusOK, wantActor: gateDeviceUserID},
		{name: "no token, till lacks the permission", device: gateDevice("pos:orders:view"), locationID: gateLocationID, wantStatus: http.StatusForbidden},
		{name: "no location", device: gateDevice(RegisterPermission), locationID: 0, wantStatus: http.StatusForbidden},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			ctx := authPkg.WithAuthUser(context.Background(), tc.device)
			if tc.token != "" {
				ctx = WithToken(ctx, tc.token)
			}
			businessID, actor, err := gate.AuthorizeRead(ctx, tc.locationID)
			if got := statusOf(err); got != tc.wantStatus {
				t.Fatalf("status %d (%v), want %d", got, err, tc.wantStatus)
			}
			if tc.wantStatus != http.StatusOK {
				return
			}
			if businessID != gateBusinessID || actor.EmployeeID != tc.wantActor || actor.RecorderID != gateDeviceUserID {
				t.Fatalf("business %d actor %+v", businessID, actor)
			}
		})
	}
}

// TestAuthorizeReadNeedsASignedInCaller refuses a request with no account.
func TestAuthorizeReadNeedsASignedInCaller(t *testing.T) {
	gate, _ := newTestGate(t)
	if _, _, err := gate.AuthorizeRead(context.Background(), gateLocationID); statusOf(err) != http.StatusForbidden {
		t.Fatalf("anonymous read: %v", err)
	}
	var nilGate *Gate
	ctx := WithToken(authPkg.WithAuthUser(context.Background(), gateDevice(RegisterPermission)), "a.b.c")
	if _, _, err := nilGate.AuthorizeRead(ctx, gateLocationID); statusOf(err) != http.StatusUnauthorized {
		t.Fatalf("a gate without a signer accepted a token: %v", err)
	}
}

// TestAuthorizeRequestTakesTheBodyToken checks a request that carries the
// token in its body is judged by it, as a header token would be.
func TestAuthorizeRequestTakesTheBodyToken(t *testing.T) {
	gate, signer := newTestGate(t)
	ctx := authPkg.WithAuthUser(context.Background(), gateDevice("pos:orders:view"))
	_, actor, err := gate.AuthorizeRequest(ctx, gateLocationID, issueGateToken(t, signer, gateCashierID, gateCashierRowID, gateLocationID))
	if err != nil || actor.EmployeeID != gateCashierID {
		t.Fatalf("actor %+v, err %v; want the PIN cashier", actor, err)
	}
	if _, _, err := gate.AuthorizeRequest(ctx, gateLocationID, issueGateToken(t, signer, gateViewerID, gateViewerRowID, gateLocationID)); statusOf(err) != http.StatusForbidden {
		t.Fatalf("viewer token: %v", err)
	}
}

// TestPINTokenNeedsTheDeviceAtItsLocation checks the account a till is logged
// in with: a PIN token never lets it act at a location it has no access to.
// The account needs no particular permission, which is the employee's to hold.
func TestPINTokenNeedsTheDeviceAtItsLocation(t *testing.T) {
	gate, signer := newTestGate(t)
	token := issueGateToken(t, signer, gateCashierID, gateCashierRowID, gateLocationID)
	scoped := func(scopes ...authorization.Scope) *authPkg.AuthUser {
		device := gateDevice("pos:orders:view")
		device.EffectiveAccess.Apps[0].PermissionScopes["pos:orders:view"] = scopes
		return device
	}
	location := func(id int64) authorization.Scope {
		return authorization.Scope{Type: "pos_location", ID: strconv.FormatInt(id, 10)}
	}
	owner, admin := scoped(location(gateLocationID+1)), scoped(location(gateLocationID+1))
	owner.EffectiveAccess.IsOwner = true
	admin.EffectiveAccess.IsAdmin = true
	suspended := scoped(location(gateLocationID))
	suspended.ProvisioningStatus = &authorization.ProvisioningStatus{State: authorization.ProvisioningState("suspended")}
	cases := []struct {
		name       string
		device     *authPkg.AuthUser
		wantStatus int
	}{
		{"owner", owner, http.StatusOK},
		{"admin", admin, http.StatusOK},
		{"business-wide member", scoped(), http.StatusOK},
		{"member at this location", scoped(location(gateLocationID)), http.StatusOK},
		{"member at this location and another", scoped(location(gateLocationID+1), location(gateLocationID)), http.StatusOK},
		{"member at another location", scoped(location(gateLocationID + 1)), http.StatusForbidden},
		{"member with no POS access", gateDevice(), http.StatusForbidden},
		{"suspended member", suspended, http.StatusForbidden},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			ctx := WithToken(authPkg.WithAuthUser(context.Background(), tc.device), token)
			if _, actor, err := gate.AuthorizeRead(ctx, gateLocationID); statusOf(err) != tc.wantStatus || (err == nil && actor.EmployeeID != gateCashierID) {
				t.Fatalf("AuthorizeRead: actor %+v, err %v, want %d", actor, err, tc.wantStatus)
			}
			// Order changes and the History ask who is acting without a
			// permission check of their own.
			if _, _, err := gate.Identify(ctx, tc.device, gateBusinessID, gateLocationID, token, time.Time{}); statusOf(err) != tc.wantStatus {
				t.Fatalf("Identify: err %v, want %d", err, tc.wantStatus)
			}
		})
	}
}

// TestPINTokenStaysInItsBusiness checks a full-access account of one business
// cannot use a token issued in another.
func TestPINTokenStaysInItsBusiness(t *testing.T) {
	gate, signer := newTestGate(t)
	other := gateDevice(RegisterPermission)
	other.BusinessID = gateBusinessID + 1
	other.EffectiveAccess.IsOwner = true
	token := issueGateToken(t, signer, gateCashierID, gateCashierRowID, gateLocationID)
	if _, err := gate.Authorize(context.Background(), other, other.BusinessID, gateLocationID, token, time.Time{}); statusOf(err) != http.StatusUnauthorized {
		t.Fatalf("a token from business %d in business %d: %v, want 401", gateBusinessID, other.BusinessID, err)
	}
}
