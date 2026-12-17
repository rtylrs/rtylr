package api

import (
	"context"
	"errors"
	"net/http"
	"testing"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/pos/storecredit/internal/application"
	"github.com/voxire/onion/internal/modules/pos/storecredit/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/currency"
	"github.com/voxire/onion/internal/testutil"
	posstatementv1 "github.com/voxire/voxie/gen/go/pos/customer_statement/v1"
)

const probeCustomer int64 = 5301

func statusOf(err error) int {
	if err == nil {
		return http.StatusOK
	}
	var coded interface{ HTTPStatusCode() int }
	if errors.As(err, &coded) {
		return coded.HTTPStatusCode()
	}
	return -1
}

// noAccount is a customer Finance has nothing for.
type noAccount struct{}

func (noAccount) CustomerAccount(context.Context, int64, int64, poscontract.CustomerAccountPeriod) (poscontract.CustomerAccount, error) {
	return poscontract.CustomerAccount{}, nil
}

func statementAPI(ctx context.Context) *StatementAPI {
	repo := infrastructure.NewRepository(testutil.DirectAuthorizationDB(ctx))
	credit := application.NewService(repo)
	credit.SetCustomerExistsReader(func(_ context.Context, _, customerID int64) (bool, error) { return customerID == probeCustomer, nil })
	service := application.NewStatementService(credit, repo)
	service.SetSources(noAccount{}, func(context.Context, int64, int64) (string, string, error) { return "Probe", "", nil })
	return &StatementAPI{Service: service}
}

func TestDirectAuthorizationMatrix(t *testing.T) {
	testutil.RunDirectAuthorizationCases(t, []testutil.DirectAuthorizationCase{
		{Name: "pos register reads a customer statement", App: authorization.AppPOS, Permission: "pos:register:use", Call: func(ctx context.Context) (any, error) {
			return statementAPI(ctx).GetCustomerStatement(ctx, &posstatementv1.GetCustomerStatementRequest{LocationId: 3001, CustomerId: probeCustomer, From: "2026-12-01"})
		}},
	})
}

// The answers a till can act on: a bad period, a customer that is not the
// business's, and one with nothing on their account.
func TestGetCustomerStatement_Answers(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	credit := application.NewService(repo)
	credit.SetCustomerExistsReader(func(_ context.Context, _, customerID int64) (bool, error) { return customerID == probeCustomer, nil })
	service := application.NewStatementService(credit, repo)
	service.SetSources(noAccount{}, func(context.Context, int64, int64) (string, string, error) { return "Probe", "+96170000001", nil })
	api := &StatementAPI{Service: service}
	ctx := auth.WithAuthUser(context.Background(), &auth.AuthUser{
		UserID: testutil.OwnerID, BusinessID: testutil.BusinessID,
		EffectiveAccess: &authorization.EffectiveAccess{Apps: []authorization.EffectiveAppAccess{{
			AppID: authorization.AppPOS, Licensed: true, HasAccess: true, Permissions: []string{"pos:register:use"},
			PermissionScopes: map[string][]authorization.Scope{"pos:register:use": {{Type: "pos_location", ID: "3001"}}},
		}}},
	})
	to := "2026-11-30"
	badTo := "soon"
	lastDay := "9999-12-31"
	for _, tc := range []struct {
		name     string
		req      *posstatementv1.GetCustomerStatementRequest
		wantCode int
	}{
		{"nothing on the account", &posstatementv1.GetCustomerStatementRequest{LocationId: 3001, CustomerId: probeCustomer, From: "2026-12-01"}, http.StatusOK},
		{"another location", &posstatementv1.GetCustomerStatementRequest{LocationId: 3002, CustomerId: probeCustomer, From: "2026-12-01"}, http.StatusForbidden},
		{"unknown customer", &posstatementv1.GetCustomerStatementRequest{LocationId: 3001, CustomerId: 5302, From: "2026-12-01"}, http.StatusNotFound},
		{"from is not a date", &posstatementv1.GetCustomerStatementRequest{LocationId: 3001, CustomerId: probeCustomer, From: "1 December"}, http.StatusBadRequest},
		{"to is not a date", &posstatementv1.GetCustomerStatementRequest{LocationId: 3001, CustomerId: probeCustomer, From: "2026-12-01", To: &badTo}, http.StatusBadRequest},
		{"ends before it starts", &posstatementv1.GetCustomerStatementRequest{LocationId: 3001, CustomerId: probeCustomer, From: "2026-12-01", To: &to}, http.StatusBadRequest},
		{"ends past what the database can hold", &posstatementv1.GetCustomerStatementRequest{LocationId: 3001, CustomerId: probeCustomer, From: "2026-12-01", To: &lastDay}, http.StatusBadRequest},
		{"starts past what the database can hold", &posstatementv1.GetCustomerStatementRequest{LocationId: 3001, CustomerId: probeCustomer, From: lastDay}, http.StatusBadRequest},
		{"starts before anything was recorded", &posstatementv1.GetCustomerStatementRequest{LocationId: 3001, CustomerId: probeCustomer, From: "0001-01-02"}, http.StatusOK},
	} {
		t.Run(tc.name, func(t *testing.T) {
			res, err := api.GetCustomerStatement(ctx, tc.req)
			if code := statusOf(err); code != tc.wantCode {
				t.Fatalf("status %d (%v), want %d", code, err, tc.wantCode)
			}
			if err == nil && (res.CustomerName != "Probe" || res.CustomerPhone != "+96170000001" || len(res.Statements) != 0) {
				t.Fatalf("response = %+v, want the contact and no statements", res)
			}
		})
	}
}

// owesMore is a Finance whose invoices do not add up to what it collects.
type owesMore struct{}

func (owesMore) CustomerAccount(context.Context, int64, int64, poscontract.CustomerAccountPeriod) (poscontract.CustomerAccount, error) {
	return poscontract.CustomerAccount{Totals: []poscontract.CustomerAccountTotal{
		{Currency: "USD", ChargedBefore: "0", PaidBefore: "0", Charged: "0", Paid: "0", DueNow: "12.00"},
	}}, nil
}

// A statement that does not match Finance is refused as a conflict, so the
// till can say what to check instead of that it could not load.
func TestGetCustomerStatement_RefusesOneThatDoesNotMatch(t *testing.T) {
	repo := infrastructure.NewRepository(testutil.OpenDB(t))
	credit := application.NewService(repo)
	credit.SetCustomerExistsReader(func(context.Context, int64, int64) (bool, error) { return true, nil })
	service := application.NewStatementService(credit, repo)
	service.SetSources(owesMore{}, func(context.Context, int64, int64) (string, string, error) { return "Probe", "", nil })
	ctx := auth.WithAuthUser(context.Background(), &auth.AuthUser{
		UserID: testutil.OwnerID, BusinessID: testutil.BusinessID,
		EffectiveAccess: &authorization.EffectiveAccess{Apps: []authorization.EffectiveAppAccess{{
			AppID: authorization.AppPOS, Licensed: true, HasAccess: true, Permissions: []string{"pos:register:use"},
			PermissionScopes: map[string][]authorization.Scope{"pos:register:use": {{Type: "pos_location", ID: "3001"}}},
		}}},
	})
	res, err := (&StatementAPI{Service: service}).GetCustomerStatement(ctx, &posstatementv1.GetCustomerStatementRequest{LocationId: 3001, CustomerId: probeCustomer, From: "2026-12-01"})
	if code := statusOf(err); code != http.StatusConflict || res != nil {
		t.Fatalf("status %d (%v) with %+v, want 409 and nothing", code, err, res)
	}
}

// Each currency is written with its own decimals, and an amount with more
// keeps them, so printed lines add up to the printed balance.
func TestAmountFormat(t *testing.T) {
	for _, tc := range []struct{ code, value, want string }{
		{"USD", "12.5", "12.50"}, {"LBP", "500000", "500000.00"}, {"JPY", "500", "500"}, {"JPY", "0.5", "0.500"}, {"KWD", "-1.25", "-1.250"},
	} {
		a, err := currency.ParseAmount(tc.value)
		if err != nil {
			t.Fatal(err)
		}
		if got := amountFormat(tc.code)(a); got != tc.want {
			t.Errorf("%s %s = %q, want %q", tc.value, tc.code, got, tc.want)
		}
	}
}
