package api

import (
	"context"
	"errors"
	"net/http"
	"strconv"
	"testing"

	"github.com/voxire/onion/internal/modules/pos/storecredit/internal/application"
	"github.com/voxire/onion/internal/modules/pos/storecredit/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/posoperator"
	"github.com/voxire/onion/internal/testutil"
	posstatementv1 "github.com/voxire/voxie/gen/go/pos/customer_statement/v1"
)

const (
	tillLocation  int64 = 3001
	otherLocation int64 = 3002
)

func posAccess(owner, admin bool, locationID int64, permissions ...string) *authorization.EffectiveAccess {
	scopes := make(map[string][]authorization.Scope, len(permissions))
	for _, permission := range permissions {
		scopes[permission] = []authorization.Scope{{Type: "pos_location", ID: strconv.FormatInt(locationID, 10)}}
	}
	return &authorization.EffectiveAccess{IsOwner: owner, IsAdmin: admin, Apps: []authorization.EffectiveAppAccess{{
		AppID: authorization.AppPOS, Licensed: true, HasAccess: true, Permissions: permissions, PermissionScopes: scopes,
	}}}
}

// employees stands in for Organization's team service.
type employees map[int64]*authorization.EffectiveAccess

func (e employees) GetEffectiveAccess(_ context.Context, _ int64, userID int64) (*authorization.EffectiveAccess, error) {
	if access, ok := e[userID]; ok {
		return access, nil
	}
	return nil, errors.New("not a member of this business")
}

func (employees) GetProvisioningStatusForBusiness(context.Context, int64, int64) (*authorization.ProvisioningStatus, error) {
	return nil, nil
}

func accessAPI(t *testing.T, gate *posoperator.Gate) *StatementAPI {
	t.Helper()
	repo := infrastructure.NewRepository(testutil.OpenDB(t))
	credit := application.NewService(repo)
	credit.SetCustomerExistsReader(func(_ context.Context, businessID, customerID int64) (bool, error) {
		return businessID == testutil.BusinessID && customerID == probeCustomer, nil
	})
	service := application.NewStatementService(credit, repo)
	service.SetSources(noAccount{}, func(context.Context, int64, int64) (string, string, error) { return "Probe", "", nil })
	return &StatementAPI{Service: service, Gate: gate}
}

func readStatement(api *StatementAPI, user *auth.AuthUser, token string, locationID int64) error {
	ctx := auth.WithAuthUser(context.Background(), user)
	if token != "" {
		ctx = posoperator.WithToken(ctx, token)
	}
	_, err := api.GetCustomerStatement(ctx, &posstatementv1.GetCustomerStatementRequest{LocationId: locationID, CustomerId: probeCustomer, From: "2026-12-01"})
	return err
}

func TestGetCustomerStatement_WhoMayRead(t *testing.T) {
	api := accessAPI(t, nil)
	for _, tc := range []struct {
		name     string
		business int64
		access   *authorization.EffectiveAccess
		want     int
	}{
		{"the owner", testutil.BusinessID, posAccess(true, false, tillLocation), http.StatusOK},
		{"an admin", testutil.BusinessID, posAccess(false, true, tillLocation), http.StatusOK},
		{"a member who uses the Register here", testutil.BusinessID, posAccess(false, false, tillLocation, posoperator.RegisterPermission), http.StatusOK},
		{"a member who uses the Register at another location", testutil.BusinessID, posAccess(false, false, otherLocation, posoperator.RegisterPermission), http.StatusForbidden},
		{"a member with other POS permissions here", testutil.BusinessID, posAccess(false, false, tillLocation, "pos:orders:view", "pos:orders:create"), http.StatusForbidden},
		{"a member with no access", testutil.BusinessID, &authorization.EffectiveAccess{}, http.StatusForbidden},
		{"an owner naming a business that is not theirs", testutil.BusinessID + 1, posAccess(true, false, tillLocation), http.StatusForbidden},
	} {
		t.Run(tc.name, func(t *testing.T) {
			user := &auth.AuthUser{UserID: testutil.OwnerID, BusinessID: tc.business, EffectiveAccess: tc.access}
			if err := readStatement(api, user, "", tillLocation); statusOf(err) != tc.want {
				t.Fatalf("error = %v, want status %d", err, tc.want)
			}
		})
	}
}

// A till sends the PIN employee's token, so it is their permission that counts
// and not the account's. The account only has to belong at the location.
func TestGetCustomerStatement_WithAPINToken(t *testing.T) {
	const cashier, viewer, elsewhere int64 = 880301, 880302, 880303
	signer, err := posoperator.NewSigner("statement-pin-test-secret-not-real")
	if err != nil {
		t.Fatal(err)
	}
	api := accessAPI(t, posoperator.NewGate(signer, employees{
		cashier:   posAccess(false, false, tillLocation, posoperator.RegisterPermission),
		viewer:    posAccess(false, false, tillLocation, "pos:orders:view"),
		elsewhere: posAccess(false, false, otherLocation, posoperator.RegisterPermission),
	}, func(context.Context, int64, int64, int64, int64) (bool, error) { return true, nil }))
	account := &auth.AuthUser{UserID: testutil.OwnerID, BusinessID: testutil.BusinessID, EffectiveAccess: posAccess(false, false, tillLocation, "pos:orders:view")}

	for _, tc := range []struct {
		name         string
		user         int64
		business, at int64
		want         int
	}{
		{"a cashier who uses the Register here", cashier, testutil.BusinessID, tillLocation, http.StatusOK},
		{"a viewer", viewer, testutil.BusinessID, tillLocation, http.StatusForbidden},
		{"a cashier of another location", elsewhere, testutil.BusinessID, tillLocation, http.StatusForbidden},
		{"a PIN entered at another location", cashier, testutil.BusinessID, otherLocation, http.StatusForbidden},
		{"a PIN entered at another business", cashier, testutil.BusinessID + 1, tillLocation, http.StatusUnauthorized},
	} {
		t.Run(tc.name, func(t *testing.T) {
			token, _, err := signer.Issue(posoperator.Identity{BusinessID: tc.business, LocationID: tc.at, UserID: tc.user, POSUserID: tc.user, DeviceUserID: account.UserID})
			if err != nil {
				t.Fatal(err)
			}
			if err := readStatement(api, account, token, tillLocation); statusOf(err) != tc.want {
				t.Fatalf("error = %v, want status %d", err, tc.want)
			}
		})
	}
}
