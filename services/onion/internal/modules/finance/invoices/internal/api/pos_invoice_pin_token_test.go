package api

import (
	"context"
	"errors"
	"fmt"
	"net/http"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/finance/invoices/internal/application"
	"github.com/voxire/onion/internal/modules/finance/invoices/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/posoperator"
	"github.com/voxire/onion/internal/testutil"
	posinvoicev1 "github.com/voxire/voxie/gen/go/pos/invoice/v1"
)

// pinAccess stands in for Organization's team service: the permissions each
// employee holds, scoped to one till.
type pinAccess struct {
	locationID  int64
	permissions map[int64][]string
}

func (p pinAccess) GetEffectiveAccess(_ context.Context, _ int64, userID int64) (*authorization.EffectiveAccess, error) {
	permissions, ok := p.permissions[userID]
	if !ok {
		return nil, errors.New("not a member of this business")
	}
	scopes := make(map[string][]authorization.Scope, len(permissions))
	for _, permission := range permissions {
		scopes[permission] = []authorization.Scope{{Type: "pos_location", ID: fmt.Sprintf("%d", p.locationID)}}
	}
	return &authorization.EffectiveAccess{Apps: []authorization.EffectiveAppAccess{{
		AppID: authorization.AppPOS, Licensed: true, HasAccess: true, Permissions: permissions, PermissionScopes: scopes,
	}}}, nil
}

func (pinAccess) GetProvisioningStatusForBusiness(context.Context, int64, int64) (*authorization.ProvisioningStatus, error) {
	return nil, nil
}

// TestPOSOpenInvoicesWithAPINToken drives the read the way a till does: the
// device account holds no Register permission, so only the PIN employee's own
// Use the Register at this till can let the read through.
func TestPOSOpenInvoicesWithAPINToken(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	stamp := time.Now().UnixNano() % 1000000
	const cashier, viewer int64 = 880201, 880202

	res, err := db.ExecContext(ctx, `INSERT INTO pos_locations (owner_id, business_id, name, currency, is_active) VALUES (?, ?, ?, 'USD', TRUE)`,
		testutil.OwnerID, testutil.BusinessID, fmt.Sprintf("PIN invoices %d", stamp))
	if err != nil {
		t.Fatal(err)
	}
	till, _ := res.LastInsertId()
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM pos_locations WHERE id = ?`, till) })
	customer := 933000000 + stamp
	res, err = db.ExecContext(ctx, `INSERT INTO finance_invoices (owner_id, business_id, invoice_number, client_name, customer_id, status, issue_date, due_date, currency, total, amount_due) VALUES (?, ?, ?, 'Client', ?, 'sent', '2026-11-01', '2026-12-01', 'USD', 45.00, 45.00)`,
		testutil.OwnerID, testutil.BusinessID, fmt.Sprintf("PIN-%d", stamp), customer)
	if err != nil {
		t.Fatal(err)
	}
	invoice, _ := res.LastInsertId()
	t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM finance_invoices WHERE id = ?`, invoice) })

	signer, err := posoperator.NewSigner("invoice-pin-test-secret-not-real")
	if err != nil {
		t.Fatal(err)
	}
	api := &POSInvoiceAPI{
		Service: application.NewRegisterService(infrastructure.NewRepository(db)),
		Gate: posoperator.NewGate(signer, pinAccess{locationID: till, permissions: map[int64][]string{
			cashier: {posoperator.RegisterPermission},
			viewer:  {"pos:orders:view"},
		}}, func(context.Context, int64, int64, int64, int64) (bool, error) { return true, nil }),
	}
	// The account reaches its location but holds no Register permission.
	deviceAt := func(locationID int64) *auth.AuthUser {
		return &auth.AuthUser{UserID: testutil.OwnerID, BusinessID: testutil.BusinessID, EffectiveAccess: &authorization.EffectiveAccess{Apps: []authorization.EffectiveAppAccess{{
			AppID: authorization.AppPOS, Licensed: true, HasAccess: true, Permissions: []string{"pos:orders:view"},
			PermissionScopes: map[string][]authorization.Scope{"pos:orders:view": {{Type: "pos_location", ID: fmt.Sprintf("%d", locationID)}}},
		}}}}
	}
	device := deviceAt(till)
	identity := func(userID int64) posoperator.Identity {
		return posoperator.Identity{BusinessID: testutil.BusinessID, LocationID: till, UserID: userID, POSUserID: userID, DeviceUserID: testutil.OwnerID}
	}
	issue := func(id posoperator.Identity) string {
		t.Helper()
		token, _, err := signer.Issue(id)
		if err != nil {
			t.Fatal(err)
		}
		return token
	}
	call := func(token string) (*posinvoicev1.ListRegisterOpenInvoicesResponse, error) {
		ctx := posoperator.WithToken(auth.WithAuthUser(context.Background(), device), token)
		return api.ListRegisterOpenInvoices(ctx, &posinvoicev1.ListRegisterOpenInvoicesRequest{LocationId: till, CustomerId: customer})
	}

	got, err := call(issue(identity(cashier)))
	if err != nil {
		t.Fatalf("cashier's PIN token: %v", err)
	}
	if len(got.GetInvoices()) != 1 || got.GetInvoices()[0].GetId() != invoice || got.GetInvoices()[0].GetAmountDue() != "45.00" {
		t.Fatalf("cashier sees %+v, want invoice %d owing 45.00", got.GetInvoices(), invoice)
	}

	otherTill := identity(cashier)
	otherTill.LocationID = till + 1
	otherBusiness := identity(cashier)
	otherBusiness.BusinessID = 991213
	for _, tc := range []struct {
		name  string
		token string
		want  int
	}{
		{"a POS Viewer's token", issue(identity(viewer)), http.StatusForbidden},
		{"a token for another till", issue(otherTill), http.StatusForbidden},
		{"a token from another business", issue(otherBusiness), http.StatusUnauthorized},
		{"not a token", "garbage", http.StatusUnauthorized},
	} {
		t.Run(tc.name, func(t *testing.T) {
			if _, err := call(tc.token); financePermissionStatus(err) != tc.want {
				t.Fatalf("error = %v, want %d", err, tc.want)
			}
		})
	}

	device = deviceAt(till + 1)
	if _, err := call(issue(identity(cashier))); financePermissionStatus(err) != http.StatusForbidden {
		t.Fatalf("cashier's PIN token on an account of another location: %v, want 403", err)
	}
}
