package api

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"net/http"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/pos/audit/internal/application"
	"github.com/voxire/onion/internal/modules/pos/audit/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/platform/poshistory"
	"github.com/voxire/onion/internal/platform/posoperator"
	"github.com/voxire/onion/internal/testutil"
	posauditv1 "github.com/voxire/voxie/gen/go/pos/audit/v1"
)

const historyTestSecret = "history-handler-test-secret-not-real"

// Two synthetic businesses that own nothing else in the test database.
const (
	readBusinessA int64 = 9300201
	readBusinessB int64 = 9300202
)

// teamAccess stands in for Organization's team service: each employee's POS
// permissions, each scoped to the locations listed for it.
type teamAccess map[int64]map[string][]int64

func (a teamAccess) GetEffectiveAccess(_ context.Context, _ int64, userID int64) (*authorization.EffectiveAccess, error) {
	grants, ok := a[userID]
	if !ok {
		return nil, errors.New("not a member of this business")
	}
	permissions := make([]string, 0, len(grants))
	scopes := make(map[string][]authorization.Scope, len(grants))
	for permission, locations := range grants {
		permissions = append(permissions, permission)
		list := make([]authorization.Scope, 0, len(locations))
		for _, location := range locations {
			list = append(list, authorization.Scope{Type: "pos_location", ID: fmt.Sprintf("%d", location)})
		}
		scopes[permission] = list
	}
	return &authorization.EffectiveAccess{Apps: []authorization.EffectiveAppAccess{{
		AppID: authorization.AppPOS, Licensed: true, HasAccess: true, Permissions: permissions, PermissionScopes: scopes,
	}}}, nil
}

func (teamAccess) GetProvisioningStatusForBusiness(context.Context, int64, int64) (*authorization.ProvisioningStatus, error) {
	return nil, nil
}

type readTenant struct {
	businessID, device, locationA, locationB, terminal int64
}

type historyFixture struct {
	api    *AuditAPI
	db     *sql.DB
	signer *posoperator.Signer
	a, b   readTenant
	// People of business A, by role. The cashier and manager also exist in B
	// under the same user ids, so a leak across businesses would show.
	cashier, manager, colleague int64
	posCashier, posManager      int64
}

func seedReadTenant(t *testing.T, db *sql.DB, businessID int64) readTenant {
	t.Helper()
	ctx := context.Background()
	exec := func(query string, args ...any) int64 {
		t.Helper()
		res, err := db.ExecContext(ctx, query, args...)
		if err != nil {
			t.Fatalf("seed: %v", err)
		}
		id, _ := res.LastInsertId()
		return id
	}
	exec(`INSERT IGNORE INTO businesses (id, name, owner_id, currency, is_active) VALUES (?, ?, ?, 'USD', TRUE)`,
		businessID, fmt.Sprintf("History Test %d", businessID), businessID)
	device := exec(`INSERT INTO users (full_name, email, password_hash, business_id) VALUES ('Till', ?, 'hash', ?)`,
		fmt.Sprintf("history-till-%d-%d@example.test", businessID, time.Now().UnixNano()), businessID)
	exec(`INSERT INTO authorization_business_members (business_id, user_id, member_type, status) VALUES (?, ?, 'member', 'active')`, businessID, device)
	locationA := exec(`INSERT INTO pos_locations (owner_id, business_id, name, currency, is_active) VALUES (?, ?, 'History A', 'USD', TRUE)`, businessID, businessID)
	locationB := exec(`INSERT INTO pos_locations (owner_id, business_id, name, currency, is_active) VALUES (?, ?, 'History B', 'USD', TRUE)`, businessID, businessID)
	terminal := exec(`INSERT INTO pos_terminals (business_id, branch_id, name) VALUES (?, ?, 'History till')`, businessID, locationA)
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, `DELETE FROM pos_audit_log WHERE business_id = ?`, businessID)
		_, _ = db.ExecContext(ctx, `DELETE FROM pos_users WHERE business_id = ?`, businessID)
		_, _ = db.ExecContext(ctx, `DELETE FROM pos_terminals WHERE business_id = ?`, businessID)
		_, _ = db.ExecContext(ctx, `DELETE FROM pos_locations WHERE business_id = ?`, businessID)
		_, _ = db.ExecContext(ctx, `DELETE FROM authorization_business_members WHERE business_id = ? AND user_id = ?`, businessID, device)
		_, _ = db.ExecContext(ctx, `DELETE FROM users WHERE id = ?`, device)
		_, _ = db.ExecContext(ctx, `DELETE FROM businesses WHERE id = ?`, businessID)
	})
	return readTenant{businessID: businessID, device: device, locationA: locationA, locationB: locationB, terminal: terminal}
}

func newHistoryFixture(t *testing.T) historyFixture {
	t.Helper()
	db := testutil.OpenDBLikeAPI(t)
	f := historyFixture{db: db, cashier: 9930001, manager: 9930002, colleague: 9930003}
	f.a = seedReadTenant(t, db, readBusinessA)
	f.b = seedReadTenant(t, db, readBusinessB)
	f.posCashier = f.posUser(t, f.a, f.cashier, "Rania Cashier")
	f.posManager = f.posUser(t, f.a, f.manager, "Karim Manager")
	f.posUser(t, f.a, f.colleague, "Joe Colleague")

	signer, err := posoperator.NewSigner(historyTestSecret)
	if err != nil {
		t.Fatal(err)
	}
	f.signer = signer
	access := teamAccess{
		f.cashier:   {"pos:register:use": {f.a.locationA}},
		f.manager:   {"pos:register:use": {f.a.locationA}, HistoryPermission: {f.a.locationA}},
		f.colleague: {"pos:orders:view": {f.a.locationA}},
	}
	gate := posoperator.NewGate(signer, access, func(context.Context, int64, int64, int64, int64) (bool, error) { return true, nil })
	service := application.NewService(context.Background(), infrastructure.NewRepository(db))
	f.api = NewAuditAPI(service, gate)
	return f
}

func (f historyFixture) posUser(t *testing.T, tenant readTenant, userID int64, name string) int64 {
	t.Helper()
	res, err := f.db.Exec(`INSERT INTO pos_users (owner_id, business_id, user_id, location_id, name, role) VALUES (?, ?, ?, ?, ?, 'cashier')`,
		tenant.businessID, tenant.businessID, userID, tenant.locationA, name)
	if err != nil {
		t.Fatalf("seed pos user: %v", err)
	}
	id, _ := res.LastInsertId()
	return id
}

// line records one History line through the real writer.
func (f historyFixture) line(t *testing.T, tenant readTenant, locationID, employeeID int64, action, key string) {
	t.Helper()
	err := f.api.Service.Record(context.Background(), poshistory.Event{
		BusinessID: tenant.businessID, BranchID: locationID, EmployeeID: employeeID, RecordedByUserID: tenant.device,
		Action: action, EntityType: poshistory.EntityRegisterEntry, Key: key, Reason: "test", After: map[string]string{"k": key},
	})
	if err != nil {
		t.Fatalf("record %s: %v", key, err)
	}
}

// oldLine writes a line two days back, past a cashier's own window.
func (f historyFixture) oldLine(t *testing.T, tenant readTenant, employeeID int64, key string) {
	t.Helper()
	if _, err := f.db.Exec(`INSERT INTO pos_audit_log (business_id, branch_id, employee_id, action, entity_type, history_key, created_at)
		VALUES (?, ?, ?, 'register.entry.recorded', 'register_entry', ?, UTC_TIMESTAMP() - INTERVAL 2 DAY)`,
		tenant.businessID, tenant.locationA, employeeID, key); err != nil {
		t.Fatalf("old line: %v", err)
	}
}

func (f historyFixture) token(t *testing.T, tenant readTenant, userID, posUserID int64) string {
	t.Helper()
	token, _, err := f.signer.Issue(posoperator.Identity{
		BusinessID: tenant.businessID, LocationID: tenant.locationA, UserID: userID, POSUserID: posUserID, DeviceUserID: tenant.device,
	})
	if err != nil {
		t.Fatal(err)
	}
	return token
}

// tillAccess is a till's account: it can take orders at its location and holds
// neither the Register nor History.
func tillAccess(locationID int64) *authorization.EffectiveAccess {
	return &authorization.EffectiveAccess{Apps: []authorization.EffectiveAppAccess{{
		AppID: authorization.AppPOS, Licensed: true, HasAccess: true, Permissions: []string{"pos:orders:view"},
		PermissionScopes: map[string][]authorization.Scope{"pos:orders:view": {{Type: "pos_location", ID: fmt.Sprintf("%d", locationID)}}},
	}}}
}

func deviceCtx(tenant readTenant, access *authorization.EffectiveAccess, token string) context.Context {
	if access == nil {
		access = tillAccess(tenant.locationA)
	}
	ctx := auth.WithAuthUser(context.Background(), &auth.AuthUser{UserID: tenant.device, BusinessID: tenant.businessID, EffectiveAccess: access})
	if token != "" {
		ctx = posoperator.WithToken(ctx, token)
	}
	return ctx
}

func ownerAccess() *authorization.EffectiveAccess {
	return &authorization.EffectiveAccess{IsOwner: true, Apps: []authorization.EffectiveAppAccess{{
		AppID: authorization.AppPOS, Licensed: true, HasAccess: true,
	}}}
}

func wideRange() (string, string) {
	now := time.Now().UTC()
	return now.Add(-7 * 24 * time.Hour).Format(time.RFC3339), now.Add(time.Hour).Format(time.RFC3339)
}

func keysOf(resp *posauditv1.ListAuditResponse) map[string]bool {
	out := map[string]bool{}
	for _, l := range resp.Logs {
		if l.AfterState != nil {
			out[*l.AfterState] = true
		} else {
			out[fmt.Sprintf("old:%d", l.EmployeeId)] = true
		}
	}
	return out
}

func status(err error) int {
	var oke *onekiterrors.Error
	if errors.As(err, &oke) {
		return oke.HTTPStatusCode()
	}
	return 0
}

// seedLines writes the same picture in both businesses: at location A the
// cashier's own line, an old line of theirs and a colleague's line; at
// location B one line. Keys carry the business so a leak names itself.
func (f historyFixture) seedLines(t *testing.T) {
	t.Helper()
	for _, tenant := range []readTenant{f.a, f.b} {
		prefix := fmt.Sprintf("b%d", tenant.businessID)
		f.line(t, tenant, tenant.locationA, f.cashier, "register.entry.recorded", prefix+"-cashier")
		f.line(t, tenant, tenant.locationA, f.colleague, "people.pin.signed_in", prefix+"-colleague")
		f.line(t, tenant, tenant.locationB, f.manager, "register.entry.recorded", prefix+"-other-location")
		f.oldLine(t, tenant, f.cashier, prefix+"-old")
	}
}

func after(businessID int64, name string) string {
	return fmt.Sprintf(`{"k": "b%d-%s"}`, businessID, name)
}

func TestListAudit_EachPersonSeesTheirScopeAndNeverAnotherBusiness(t *testing.T) {
	f := newHistoryFixture(t)
	f.seedLines(t)
	from, to := wideRange()
	a := f.a.businessID

	cases := []struct {
		name      string
		ctx       context.Context
		location  int64
		employee  int64
		wantScope string
		want      []string
		wantOld   bool
	}{
		{
			name: "cashier sees only their own recent lines at their location",
			ctx:  deviceCtx(f.a, nil, f.token(t, f.a, f.cashier, f.posCashier)), location: f.a.locationA,
			wantScope: "own", want: []string{after(a, "cashier")},
		},
		{
			name: "cashier asking for a colleague still sees only their own",
			ctx:  deviceCtx(f.a, nil, f.token(t, f.a, f.cashier, f.posCashier)), location: f.a.locationA, employee: f.colleague,
			wantScope: "own", want: []string{after(a, "cashier")},
		},
		{
			name: "manager sees everyone at the location, older lines too",
			ctx:  deviceCtx(f.a, nil, f.token(t, f.a, f.manager, f.posManager)), location: f.a.locationA,
			wantScope: "location", want: []string{after(a, "cashier"), after(a, "colleague")}, wantOld: true,
		},
		{
			name: "owner from the Portal sees every location of their business",
			ctx:  deviceCtx(f.a, ownerAccess(), ""), wantScope: "business",
			want: []string{after(a, "cashier"), after(a, "colleague"), after(a, "other-location")}, wantOld: true,
		},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			resp, err := f.api.ListAudit(tc.ctx, &posauditv1.ListAuditRequest{
				From: from, To: to, LocationId: tc.location, EmployeeId: tc.employee,
			})
			if err != nil {
				t.Fatalf("ListAudit: %v", err)
			}
			if resp.Scope != tc.wantScope {
				t.Errorf("scope = %q, want %q", resp.Scope, tc.wantScope)
			}
			for _, l := range resp.Logs {
				if l.BusinessId != a {
					t.Fatalf("line %d of business %d leaked into business %d", l.Id, l.BusinessId, a)
				}
			}
			got := keysOf(resp)
			oldCount := 0
			for _, l := range resp.Logs {
				if l.AfterState == nil {
					oldCount++
				}
			}
			if (oldCount > 0) != tc.wantOld {
				t.Errorf("old line shown = %v, want %v", oldCount > 0, tc.wantOld)
			}
			if len(resp.Logs)-oldCount != len(tc.want) {
				t.Errorf("got %d recent lines %v, want %v", len(resp.Logs)-oldCount, got, tc.want)
			}
			for _, w := range tc.want {
				if !got[w] {
					t.Errorf("missing %s in %v", w, got)
				}
			}
		})
	}
}

func TestListAudit_RefusesWhoeverMayNotRead(t *testing.T) {
	f := newHistoryFixture(t)
	from, to := wideRange()
	memberAccess := &authorization.EffectiveAccess{Apps: []authorization.EffectiveAppAccess{{
		AppID: authorization.AppPOS, Licensed: true, HasAccess: true, Permissions: []string{"pos:orders:view", "pos:reports:view"},
	}}}
	locationManager := &authorization.EffectiveAccess{Apps: []authorization.EffectiveAppAccess{{
		AppID: authorization.AppPOS, Licensed: true, HasAccess: true, Permissions: []string{HistoryPermission},
		PermissionScopes: map[string][]authorization.Scope{HistoryPermission: {{Type: "pos_location", ID: fmt.Sprintf("%d", f.a.locationA)}}},
	}}}

	cases := []struct {
		name     string
		ctx      context.Context
		location int64
		want     int
	}{
		{"every location without History everywhere", deviceCtx(f.a, memberAccess, ""), 0, http.StatusForbidden},
		{"every location with History at one location only", deviceCtx(f.a, locationManager, ""), 0, http.StatusForbidden},
		{"History at one location, reading another", deviceCtx(f.a, locationManager, ""), f.a.locationB, http.StatusForbidden},
		{"a PIN employee without the Register or History", deviceCtx(f.a, nil, f.token(t, f.a, f.colleague, 1)), f.a.locationA, http.StatusForbidden},
		{"a PIN token from another business", deviceCtx(f.a, nil, f.token(t, f.b, f.cashier, f.posCashier)), f.a.locationA, http.StatusUnauthorized},
		{"a PIN token for another location", deviceCtx(f.a, nil, f.token(t, f.a, f.cashier, f.posCashier)), f.a.locationB, http.StatusForbidden},
		{"a PIN employee on an account of another location", deviceCtx(f.a, tillAccess(f.a.locationB), f.token(t, f.a, f.cashier, f.posCashier)), f.a.locationA, http.StatusForbidden},
		{"a device without the Register and no PIN", deviceCtx(f.a, nil, ""), f.a.locationA, http.StatusForbidden},
		{"a PIN employee on the owner's device asking for every location", deviceCtx(f.a, ownerAccess(), f.token(t, f.a, f.cashier, f.posCashier)), 0, http.StatusBadRequest},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			_, err := f.api.ListAudit(tc.ctx, &posauditv1.ListAuditRequest{From: from, To: to, LocationId: tc.location})
			if got := status(err); got != tc.want {
				t.Fatalf("status = %d (%v), want %d", got, err, tc.want)
			}
		})
	}
}

func TestListAudit_AnotherBusinessPlaceIsNotFound(t *testing.T) {
	f := newHistoryFixture(t)
	f.seedLines(t)
	from, to := wideRange()
	owner := deviceCtx(f.a, ownerAccess(), "")

	cases := []struct {
		name string
		req  *posauditv1.ListAuditRequest
	}{
		{"a location of business B", &posauditv1.ListAuditRequest{From: from, To: to, LocationId: f.b.locationA}},
		{"a register of business B", &posauditv1.ListAuditRequest{From: from, To: to, TerminalId: f.b.terminal}},
		{"a register of business B at a location of A", &posauditv1.ListAuditRequest{From: from, To: to, LocationId: f.a.locationA, TerminalId: f.b.terminal}},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			_, err := f.api.ListAudit(owner, tc.req)
			if got := status(err); got != http.StatusNotFound {
				t.Fatalf("status = %d (%v), want %d", got, err, http.StatusNotFound)
			}
		})
	}

	own, err := f.api.ListAudit(owner, &posauditv1.ListAuditRequest{From: from, To: to, LocationId: f.a.locationA, TerminalId: f.a.terminal})
	if err != nil {
		t.Fatalf("own register: %v", err)
	}
	if own.Scope != "business" && own.Scope != "location" {
		t.Errorf("own register scope = %q", own.Scope)
	}
}

func TestListAudit_FiltersAndPages(t *testing.T) {
	f := newHistoryFixture(t)
	f.seedLines(t)
	from, to := wideRange()
	owner := deviceCtx(f.a, ownerAccess(), "")

	people, err := f.api.ListAudit(owner, &posauditv1.ListAuditRequest{From: from, To: to, Group: "people"})
	if err != nil {
		t.Fatal(err)
	}
	if len(people.Logs) != 1 || people.Logs[0].Action != "people.pin.signed_in" {
		t.Fatalf("group people returned %v", keysOf(people))
	}
	if name := people.Logs[0].EmployeeName; name == nil || *name != "Joe Colleague" {
		t.Errorf("employee name = %v, want Joe Colleague", name)
	}
	if reason := people.Logs[0].Reason; reason == nil || *reason != "test" {
		t.Errorf("reason = %v, want test", reason)
	}

	register, err := f.api.ListAudit(owner, &posauditv1.ListAuditRequest{From: from, To: to, LocationId: f.a.locationB})
	if err != nil {
		t.Fatal(err)
	}
	if got := keysOf(register); len(got) != 1 || !got[after(f.a.businessID, "other-location")] {
		t.Errorf("location B returned %v", got)
	}

	seen := map[int64]bool{}
	cursor := ""
	for page := 0; page < 10; page++ {
		resp, err := f.api.ListAudit(owner, &posauditv1.ListAuditRequest{From: from, To: to, Limit: 1, Cursor: cursor})
		if err != nil {
			t.Fatal(err)
		}
		if len(resp.Logs) > 1 {
			t.Fatalf("page of %d lines with limit 1", len(resp.Logs))
		}
		for _, l := range resp.Logs {
			if seen[l.Id] {
				t.Fatalf("line %d repeated across pages", l.Id)
			}
			seen[l.Id] = true
		}
		if resp.NextCursor == "" {
			break
		}
		cursor = resp.NextCursor
	}
	if len(seen) != 4 {
		t.Errorf("paged through %d lines, want 4", len(seen))
	}

	for _, req := range []*posauditv1.ListAuditRequest{
		{From: "2026-12-01", To: to},
		{From: to, To: from},
		{From: from, To: to, Group: "orders"},
		{From: from, To: to, Cursor: "not-a-cursor"},
	} {
		if _, err := f.api.ListAudit(owner, req); status(err) != http.StatusBadRequest {
			t.Errorf("%+v: got %v, want 400", req, err)
		}
	}
}
