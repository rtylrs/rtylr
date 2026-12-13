package api

import (
	"context"
	"testing"

	"github.com/voxire/onion/internal/modules/finance/invoices/internal/application"
	"github.com/voxire/onion/internal/modules/finance/invoices/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/testutil"
	financeinvoicesv1 "github.com/voxire/voxie/gen/go/finance/invoices/v1"
	posinvoicev1 "github.com/voxire/voxie/gen/go/pos/invoice/v1"
)

func TestDirectAuthorizationMatrix(t *testing.T) {
	cases := []testutil.DirectAuthorizationCase{
		{Name: "pos register lists open invoices", App: authorization.AppPOS, Permission: "pos:register:use", Call: func(ctx context.Context) (any, error) {
			api := &POSInvoiceAPI{Service: application.NewRegisterService(infrastructure.NewRepository(testutil.DirectAuthorizationDB(ctx)))}
			return api.ListRegisterOpenInvoices(ctx, &posinvoicev1.ListRegisterOpenInvoicesRequest{LocationId: 3001, CustomerId: 5301})
		}},
		{Name: "finance invoices view", App: authorization.AppFinance, Permission: "finance:invoices:view", Call: func(ctx context.Context) (any, error) {
			response, err := NewInvoicesAPI(newInvoicesServiceForTest(testutil.DirectAuthorizationDB(ctx))).ListInvoices(ctx, nil)
			return response, err
		}},
		{Name: "finance invoices create", App: authorization.AppFinance, Permission: "finance:invoices:create", Call: func(ctx context.Context) (any, error) {
			response, err := NewInvoicesAPI(newInvoicesServiceForTest(testutil.DirectAuthorizationDB(ctx))).CreateInvoice(ctx, &financeinvoicesv1.CreateInvoiceRequest{ClientName: "Authorization Probe", IssueDate: "2026-08-27", DueDate: "2026-09-27", Currency: "USD", Items: []*financeinvoicesv1.InvoiceItem{{Description: "Authorization Probe", Quantity: 1, UnitPrice: 1}}})
			return response, err
		}},
		{Name: "finance invoices set project", App: authorization.AppFinance, Permission: "finance:invoices:create", Call: func(ctx context.Context) (any, error) {
			projectID := int64(0)
			response, err := NewInvoicesAPI(newInvoicesServiceForTest(testutil.DirectAuthorizationDB(ctx))).SetInvoiceProject(ctx, &financeinvoicesv1.SetInvoiceProjectRequest{Id: 7401, Body: &financeinvoicesv1.SetInvoiceProjectBody{ProjectId: &projectID}})
			return response, err
		}},
		{Name: "finance invoices send", App: authorization.AppFinance, Permission: "finance:invoices:send", Call: func(ctx context.Context) (any, error) {
			response, err := NewInvoicesAPI(newInvoicesServiceForTest(testutil.DirectAuthorizationDB(ctx))).SendInvoice(ctx, &financeinvoicesv1.SendInvoiceRequest{Id: 7401})
			return response, err
		}},
		{Name: "finance tax configure", App: authorization.AppFinance, Permission: "finance:tax:configure", Call: func(ctx context.Context) (any, error) {
			response, err := (&ListTaxConfigHandler{FinanceService: newInvoicesServiceForTest(testutil.DirectAuthorizationDB(ctx))}).Serve(ctx, &ListTaxConfigRequest{})
			return response, err
		}},
	}
	testutil.RunDirectAuthorizationCases(t, cases)
}
