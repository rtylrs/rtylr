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
			Service: application.NewService(context.Background(), infrastructure.NewRepository(db), usdBase),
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

// deviceCtxWith is the till's account with its access changed.
func deviceCtxWith(tenant registerTenant, change func(*authorization.EffectiveAccess)) context.Context {
	device, _ := auth.GetAuthUser(registerCtx(tenant, "pos:orders:view"))
	change(device.EffectiveAccess)
	return auth.WithAuthUser(context.Background(), device)
}

// A till records under a PIN employee only at a location its own account can
// reach. The account needs no Register permission of its own.
func TestRegisterEntryWithAPINTokenNeedsTheDeviceAtTheLocation(t *testing.T) {
	f := newOperatorFixture(t, time.Now())
	token := f.token(t, f.cashier())
	elsewhere := []authorization.Scope{{Type: "pos_location", ID: fmt.Sprintf("%d", f.tenant.branchID+1)}}
	for _, tc := range []struct {
		name   string
		change func(*authorization.EffectiveAccess)
		want   int
	}{
		{"owner", func(a *authorization.EffectiveAccess) {
			a.IsOwner, a.Apps[0].PermissionScopes["pos:orders:view"] = true, elsewhere
		}, http.StatusOK},
		{"admin", func(a *authorization.EffectiveAccess) {
			a.IsAdmin, a.Apps[0].PermissionScopes["pos:orders:view"] = true, elsewhere
		}, http.StatusOK},
		{"business-wide member", func(a *authorization.EffectiveAccess) {
			a.Apps[0].PermissionScopes["pos:orders:view"] = []authorization.Scope{}
		}, http.StatusOK},
		{"member at this location", func(*authorization.EffectiveAccess) {}, http.StatusOK},
		{"member at another location", func(a *authorization.EffectiveAccess) {
			a.Apps[0].PermissionScopes["pos:orders:view"] = elsewhere
		}, http.StatusForbidden},
	} {
		t.Run(tc.name, func(t *testing.T) {
			clientEntryID := fmt.Sprintf("pin-%d", time.Now().UnixNano())
			req := entryRequest(f.tenant, clientEntryID, "drop", 4)
			req.OperatorToken = &token
			_, err := f.api.CreateRegisterEntry(deviceCtxWith(f.tenant, tc.change), req)
			wantEntries := 1
			if tc.want == http.StatusOK {
				if err != nil {
					t.Fatalf("create: %v", err)
				}
			} else {
				wantEntries = 0
				if cashStatus(err) != tc.want {
					t.Fatalf("error = %v, want %d", err, tc.want)
				}
			}
			if n := countEntries(t, testutil.OpenDB(t), f.tenant.businessID, clientEntryID); n != wantEntries {
				t.Fatalf("%d entries recorded, want %d", n, wantEntries)
			}
		})
	}
}

// The time an entry claims and the time the server receives it are both
// bounded: a claimed time inside the shift never revives a token whose sync
// window has closed.
func TestRegisterEntryPINTokenTimeBounds(t *testing.T) {
	window := posoperator.Lifetime + posoperator.Grace
	for _, tc := range []struct {
		name string
		// signedIn is how long ago the employee entered their PIN, and made
		// how long after that the entry says it was made.
		signedIn, made time.Duration
		want           int
	}{
		{"made in the shift, synced just inside the window", window - time.Minute, 2 * time.Hour, http.StatusOK},
		{"made in the shift, synced just after the window", window + time.Minute, 2 * time.Hour, http.StatusUnauthorized},
		{"made in the shift, synced a month later", 30 * 24 * time.Hour, 2 * time.Hour, http.StatusUnauthorized},
		{"made before the PIN sign-in", time.Hour, -time.Hour, http.StatusUnauthorized},
		{"made in the future", time.Hour, 2 * time.Hour, http.StatusUnauthorized},
		{"made after the token expired", 24 * time.Hour, posoperator.Lifetime + time.Minute, http.StatusUnauthorized},
	} {
		t.Run(tc.name, func(t *testing.T) {
			signedInAt := time.Now().Add(-tc.signedIn)
			f := newOperatorFixture(t, signedInAt)
			token := f.token(t, f.cashier())
			f.api.Gate.Signer = f.signer.WithClock(time.Now)
			f.expectEntryAt(t, token, signedInAt.Add(tc.made).UTC().Format(time.RFC3339), tc.want)
		})
	}
}

// The zero time, in any time zone, is a malformed time and not a missing one.
// It is refused for good, so a till does not keep sending the entry.
func TestRegisterEntryRefusesTheZeroTime(t *testing.T) {
	f := newOperatorFixture(t, time.Now())
	for _, occurredAt := range []string{"0001-01-01T00:00:00Z", "0001-01-01T00:00:00+02:00"} {
		for name, token := range map[string]string{"with a PIN sign-in": f.token(t, f.cashier()), "without one": ""} {
			t.Run(occurredAt+" "+name, func(t *testing.T) {
				f.expectEntryAt(t, token, occurredAt, http.StatusBadRequest)
			})
		}
	}
}

// expectEntryAt sends one entry and one currency swap made at occurredAt and
// checks both get the same answer, and that a refused entry is not stored.
func (f operatorFixture) expectEntryAt(t *testing.T, token, occurredAt string, want int) {
	t.Helper()
	clientEntryID := fmt.Sprintf("pin-%d", time.Now().UnixNano())
	req := entryRequest(f.tenant, clientEntryID, "drop", 7)
	req.OccurredAt = &occurredAt
	if token != "" {
		req.OperatorToken = &token
	}
	_, err := f.api.CreateRegisterEntry(registerCtx(f.tenant, "pos:register:use"), req)
	wantEntries := 0
	if want == http.StatusOK {
		wantEntries = 1
		if err != nil {
			t.Fatalf("create: %v", err)
		}
	} else if cashStatus(err) != want {
		t.Fatalf("entry error = %v, want %d", err, want)
	}
	if n := countEntries(t, testutil.OpenDB(t), f.tenant.businessID, clientEntryID); n != wantEntries {
		t.Fatalf("%d entries recorded, want %d", n, wantEntries)
	}
	if want == http.StatusOK {
		return
	}
	swap := swapRequest(f.tenant, "USD", 1, "EUR", 1)
	swap.OperatorToken, swap.OccurredAt = req.OperatorToken, &occurredAt
	if _, err := f.api.CreateCurrencySwap(registerCtx(f.tenant, "pos:register:use"), swap); cashStatus(err) != want {
		t.Fatalf("swap error = %v, want %d", err, want)
	}
}

// A queued entry with no PIN token is still recorded under the till's account
// with no PIN employee, weeks after it was made.
func TestQueuedRegisterEntryWithoutATokenIsStillAccepted(t *testing.T) {
	f := newOperatorFixture(t, time.Now())
	occurredAt := time.Now().Add(-29 * 24 * time.Hour).UTC().Format(time.RFC3339)
	req := entryRequest(f.tenant, fmt.Sprintf("pin-%d", time.Now().UnixNano()), "drop", 2)
	req.OccurredAt = &occurredAt
	response, err := f.api.CreateRegisterEntry(registerCtx(f.tenant, "pos:register:use"), req)
	if err != nil {
		t.Fatalf("create: %v", err)
	}
	if entry := response.GetEntry(); entry.GetEmployeeId() != f.tenant.userID || entry.PosUserId != nil {
		t.Fatalf("employee %d pos_user %v, want %d and none", entry.GetEmployeeId(), entry.PosUserId, f.tenant.userID)
	}
}
