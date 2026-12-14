package api

import (
	"context"
	"errors"
	"fmt"
	"net/http"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/application"
	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/posoperator"
	"github.com/voxire/onion/internal/testutil"
)

const operatorTestSecret = "operator-handler-test-secret-not-real"

// fakeEmployeeAccess stands in for Organization's team service: the
// permissions each employee holds at the location, by user id.
type fakeEmployeeAccess struct {
	permissions map[int64][]string
	locationID  int64
	suspended   map[int64]bool
	// elsewhere scopes a user's permissions to another location.
	elsewhere map[int64]bool
}

func (f fakeEmployeeAccess) GetEffectiveAccess(_ context.Context, _ int64, userID int64) (*authorization.EffectiveAccess, error) {
	permissions, ok := f.permissions[userID]
	if !ok {
		return nil, errors.New("not a member of this business")
	}
	locationID := f.locationID
	if f.elsewhere[userID] {
		locationID++
	}
	scopes := make(map[string][]authorization.Scope, len(permissions))
	for _, permission := range permissions {
		scopes[permission] = []authorization.Scope{{Type: "pos_location", ID: fmt.Sprintf("%d", locationID)}}
	}
	return &authorization.EffectiveAccess{Apps: []authorization.EffectiveAppAccess{{
		AppID: authorization.AppPOS, Licensed: true, HasAccess: true, Permissions: permissions, PermissionScopes: scopes,
	}}}, nil
}

func (f fakeEmployeeAccess) GetProvisioningStatusForBusiness(_ context.Context, _ int64, userID int64) (*authorization.ProvisioningStatus, error) {
	if f.suspended[userID] {
		return &authorization.ProvisioningStatus{State: authorization.ProvisioningState("suspended")}, nil
	}
	return nil, nil
}

// fakeRoster stands in for the POS users module: every token's roster row is
// active unless deactivated names it.
type fakeRoster struct {
	deactivated map[int64]bool
}

func (f fakeRoster) onRoster(_ context.Context, _, _, _, posUserID int64) (bool, error) {
	return !f.deactivated[posUserID], nil
}

type operatorFixture struct {
	api    *CashAPI
	signer *posoperator.Signer
	tenant registerTenant
	roster fakeRoster
}

// The device account (tenant.userID) holds only cash view, so any entry that
// succeeds was allowed by the PIN employee's own permission.
const (
	cashierUserID = 880101
	cashierPOS    = 4401
	viewerUserID  = 880102
	viewerPOS     = 4402
)

func newOperatorFixture(t *testing.T, now time.Time) operatorFixture {
	t.Helper()
	db := testutil.OpenDB(t)
	tenant := seedRegisterTenant(t, db, testutil.OwnerID, "USD")
	signer, err := posoperator.NewSigner(operatorTestSecret)
	if err != nil {
		t.Fatal(err)
	}
	signer = signer.WithClock(func() time.Time { return now })
	roster := fakeRoster{deactivated: map[int64]bool{}}
	return operatorFixture{
		api: &CashAPI{
			Service: application.NewService(context.Background(), infrastructure.NewRepository(db, usdBase)),
			Gate: posoperator.NewGate(signer, fakeEmployeeAccess{
				locationID: tenant.branchID,
				permissions: map[int64][]string{
					cashierUserID: {"pos:register:use", "pos:cash:view"},
					viewerUserID:  {"pos:cash:view"},
				},
				suspended: map[int64]bool{},
				elsewhere: map[int64]bool{},
			}, roster.onRoster),
			History: &memoryHistory{},
		},
		signer: signer,
		tenant: tenant,
		roster: roster,
	}
}

func (f operatorFixture) token(t *testing.T, id posoperator.Identity) string {
	t.Helper()
	token, _, err := f.signer.Issue(id)
	if err != nil {
		t.Fatalf("issue: %v", err)
	}
	return token
}

func (f operatorFixture) cashier() posoperator.Identity {
	return posoperator.Identity{BusinessID: f.tenant.businessID, LocationID: f.tenant.branchID, UserID: cashierUserID, POSUserID: cashierPOS, DeviceUserID: f.tenant.userID}
}

func TestRegisterEntryWithAPINTokenNamesTheEmployee(t *testing.T) {
	f := newOperatorFixture(t, time.Now())
	req := entryRequest(f.tenant, fmt.Sprintf("pin-%d", time.Now().UnixNano()), "cash_in", 12.5)
	token := f.token(t, f.cashier())
	req.OperatorToken = &token

	response, err := f.api.CreateRegisterEntry(registerCtx(f.tenant, "pos:cash:view"), req)
	if err != nil {
		t.Fatalf("create: %v", err)
	}
	entry := response.GetEntry()
	if entry.GetEmployeeId() != cashierUserID || entry.GetPosUserId() != cashierPOS || entry.GetRecordedByUserId() != f.tenant.userID {
		t.Fatalf("employee %d pos_user %d recorded_by %d, want %d %d %d",
			entry.GetEmployeeId(), entry.GetPosUserId(), entry.GetRecordedByUserId(), cashierUserID, cashierPOS, f.tenant.userID)
	}
}

// The permission is the employee's, not the device's: a device that holds
// Use the Register cannot lend it to an employee who does not.
func TestRegisterEntryChecksTheEmployeeNotTheDevice(t *testing.T) {
	f := newOperatorFixture(t, time.Now())
	viewer := f.cashier()
	viewer.UserID, viewer.POSUserID = viewerUserID, viewerPOS
	token := f.token(t, viewer)
	req := entryRequest(f.tenant, fmt.Sprintf("pin-%d", time.Now().UnixNano()), "drop", 5)
	req.OperatorToken = &token

	_, err := f.api.CreateRegisterEntry(registerCtx(f.tenant, "pos:register:use", "pos:cash:view"), req)
	if cashStatus(err) != http.StatusForbidden {
		t.Fatalf("viewer's entry error = %v, want 403", err)
	}

	suspended := f.cashier()
	f.api.Gate.Access.(fakeEmployeeAccess).suspended[cashierUserID] = true
	token = f.token(t, suspended)
	req = entryRequest(f.tenant, fmt.Sprintf("pin-%d", time.Now().UnixNano()), "drop", 5)
	req.OperatorToken = &token
	if _, err := f.api.CreateRegisterEntry(registerCtx(f.tenant, "pos:register:use"), req); cashStatus(err) != http.StatusForbidden {
		t.Fatalf("suspended cashier's entry error = %v, want 403", err)
	}
}

func TestRegisterEntryRefusesATokenFromElsewhere(t *testing.T) {
	f := newOperatorFixture(t, time.Now())
	otherBusiness := f.cashier()
	otherBusiness.BusinessID = 991212
	otherDevice := f.cashier()
	otherDevice.DeviceUserID = f.tenant.userID + 1
	otherLocation := f.cashier()
	otherLocation.LocationID = f.tenant.branchID + 1
	cases := []struct {
		name  string
		token string
		want  int
	}{
		{"another business", f.token(t, otherBusiness), http.StatusUnauthorized},
		{"another device account", f.token(t, otherDevice), http.StatusUnauthorized},
		{"another location", f.token(t, otherLocation), http.StatusForbidden},
		{"not a token", "garbage", http.StatusUnauthorized},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			clientEntryID := fmt.Sprintf("pin-%d", time.Now().UnixNano())
			req := entryRequest(f.tenant, clientEntryID, "cash_out", 3)
			req.OperatorToken = &tc.token
			// The device itself holds Use the Register: a bad token must not
			// fall back to it.
			_, err := f.api.CreateRegisterEntry(registerCtx(f.tenant, "pos:register:use"), req)
			if cashStatus(err) != tc.want {
				t.Fatalf("error = %v, want %d", err, tc.want)
			}
			if n := countEntries(t, testutil.OpenDB(t), f.tenant.businessID, clientEntryID); n != 0 {
				t.Fatalf("%d entries recorded, want 0", n)
			}
		})
	}
}

// An entry made offline during the shift syncs days later; one made after
// the token expired is refused, and the POS asks for the PIN again.
func TestRegisterEntryOfflineGrace(t *testing.T) {
	shift := time.Now().Add(-3 * 24 * time.Hour).UTC().Truncate(time.Second)
	issuer := newOperatorFixture(t, shift)
	token := issuer.token(t, issuer.cashier())

	f := issuer
	signer, err := posoperator.NewSigner(operatorTestSecret)
	if err != nil {
		t.Fatal(err)
	}
	f.api.Gate.Signer = signer

	madeDuringShift := shift.Add(2 * time.Hour).Format(time.RFC3339)
	req := entryRequest(f.tenant, fmt.Sprintf("pin-%d", time.Now().UnixNano()), "drop", 7)
	req.OperatorToken, req.OccurredAt = &token, &madeDuringShift
	response, err := f.api.CreateRegisterEntry(registerCtx(f.tenant, "pos:cash:view"), req)
	if err != nil {
		t.Fatalf("entry made during the shift: %v", err)
	}
	if response.GetEntry().GetEmployeeId() != cashierUserID {
		t.Fatalf("employee = %d, want %d", response.GetEntry().GetEmployeeId(), cashierUserID)
	}

	madeAfterExpiry := shift.Add(posoperator.Lifetime + time.Hour).Format(time.RFC3339)
	req = entryRequest(f.tenant, fmt.Sprintf("pin-%d", time.Now().UnixNano()), "drop", 7)
	req.OperatorToken, req.OccurredAt = &token, &madeAfterExpiry
	if _, err := f.api.CreateRegisterEntry(registerCtx(f.tenant, "pos:register:use"), req); cashStatus(err) != http.StatusUnauthorized {
		t.Fatalf("entry made after expiry error = %v, want 401", err)
	}
}

// Without a token the entry names the device account, which must hold Use
// the Register itself, until every till sends one.
func TestRegisterEntryWithoutATokenNamesTheDevice(t *testing.T) {
	f := newOperatorFixture(t, time.Now())
	req := entryRequest(f.tenant, fmt.Sprintf("pin-%d", time.Now().UnixNano()), "drop", 2)
	if _, err := f.api.CreateRegisterEntry(registerCtx(f.tenant, "pos:cash:view"), req); cashStatus(err) != http.StatusForbidden {
		t.Fatalf("device without the permission error = %v, want 403", err)
	}
	response, err := f.api.CreateRegisterEntry(registerCtx(f.tenant, "pos:register:use"), req)
	if err != nil {
		t.Fatalf("create: %v", err)
	}
	entry := response.GetEntry()
	if entry.GetEmployeeId() != f.tenant.userID || entry.PosUserId != nil {
		t.Fatalf("employee %d pos_user %v, want %d and none", entry.GetEmployeeId(), entry.PosUserId, f.tenant.userID)
	}
}

func TestRegisterEntryRefusesATokenWhenTokensAreOff(t *testing.T) {
	f := newOperatorFixture(t, time.Now())
	token := f.token(t, f.cashier())
	f.api.Gate.Signer = nil
	req := entryRequest(f.tenant, fmt.Sprintf("pin-%d", time.Now().UnixNano()), "drop", 2)
	req.OperatorToken = &token
	if _, err := f.api.CreateRegisterEntry(registerCtx(f.tenant, "pos:register:use"), req); cashStatus(err) != http.StatusUnauthorized {
		t.Fatalf("error = %v, want 401", err)
	}
}

// Use the Register scoped to another location does not count at this one,
// for the PIN employee or for a device sending no token.
func TestRegisterEntryNeedsThePermissionAtThisLocation(t *testing.T) {
	f := newOperatorFixture(t, time.Now())
	f.api.Gate.Access.(fakeEmployeeAccess).elsewhere[cashierUserID] = true
	token := f.token(t, f.cashier())
	req := entryRequest(f.tenant, fmt.Sprintf("pin-%d", time.Now().UnixNano()), "drop", 4)
	req.OperatorToken = &token
	if _, err := f.api.CreateRegisterEntry(registerCtx(f.tenant, "pos:register:use"), req); cashStatus(err) != http.StatusForbidden {
		t.Fatalf("employee scoped elsewhere error = %v, want 403", err)
	}

	device, _ := auth.GetAuthUser(registerCtx(f.tenant, "pos:register:use"))
	device.EffectiveAccess.Apps[0].PermissionScopes["pos:register:use"] = []authorization.Scope{{Type: "pos_location", ID: fmt.Sprintf("%d", f.tenant.branchID+1)}}
	req = entryRequest(f.tenant, fmt.Sprintf("pin-%d", time.Now().UnixNano()), "drop", 4)
	if _, err := f.api.CreateRegisterEntry(auth.WithAuthUser(context.Background(), device), req); cashStatus(err) != http.StatusForbidden {
		t.Fatalf("device scoped elsewhere error = %v, want 403", err)
	}
}

// Deactivating the employee on the POS roster stops their token at once,
// before it expires.
func TestRegisterEntryRefusesADeactivatedEmployee(t *testing.T) {
	f := newOperatorFixture(t, time.Now())
	token := f.token(t, f.cashier())
	f.roster.deactivated[cashierPOS] = true
	clientEntryID := fmt.Sprintf("pin-%d", time.Now().UnixNano())
	req := entryRequest(f.tenant, clientEntryID, "drop", 4)
	req.OperatorToken = &token
	if _, err := f.api.CreateRegisterEntry(registerCtx(f.tenant, "pos:register:use"), req); cashStatus(err) != http.StatusForbidden {
		t.Fatalf("deactivated employee error = %v, want 403", err)
	}
	if n := countEntries(t, testutil.OpenDB(t), f.tenant.businessID, clientEntryID); n != 0 {
		t.Fatalf("%d entries recorded, want 0", n)
	}
}

func TestRegisterEntryRefusesATokenWithoutARosterReader(t *testing.T) {
	f := newOperatorFixture(t, time.Now())
	token := f.token(t, f.cashier())
	f.api.Gate.Roster = nil
	req := entryRequest(f.tenant, fmt.Sprintf("pin-%d", time.Now().UnixNano()), "drop", 2)
	req.OperatorToken = &token
	if _, err := f.api.CreateRegisterEntry(registerCtx(f.tenant, "pos:register:use"), req); cashStatus(err) != http.StatusUnauthorized {
		t.Fatalf("error = %v, want 401", err)
	}
}
