package invoices

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"net/http"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/finance/invoices/internal/api"
	"github.com/voxire/onion/internal/modules/finance/invoices/internal/application"
	"github.com/voxire/onion/internal/modules/finance/invoices/internal/domain"
	moduleinfra "github.com/voxire/onion/internal/modules/finance/invoices/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/email"
	"github.com/voxire/onion/internal/platform/eventbus"
	platformjobs "github.com/voxire/onion/internal/platform/jobs"
	"github.com/voxire/onion/internal/platform/money"
	"github.com/voxire/onion/internal/platform/posoperator"
	financedashboardv1 "github.com/voxire/voxie/gen/go/finance/dashboard/v1"
	financeinvoicespaymentsv1 "github.com/voxire/voxie/gen/go/finance/invoices/payments/v1"
	financeinvoicesv1 "github.com/voxire/voxie/gen/go/finance/invoices/v1"
	financereportv1 "github.com/voxire/voxie/gen/go/finance/report/v1"
	posinvoicev1 "github.com/voxire/voxie/gen/go/pos/invoice/v1"
)

type Module struct {
	service   *application.Service
	register  *application.RegisterService
	posCharge *application.POSChargeService
	account   poscontract.CustomerAccountReader
	gate      *posoperator.Gate
}

type BillableTimeEntry = domain.BillableTimeEntry

// InvoiceNotice is one thing to tell people about an invoice.
type InvoiceNotice = domain.InvoiceNotice

// InvoiceNotifier delivers invoice notices; an adapter over notifications.
type InvoiceNotifier = domain.InvoiceNotifier

// Invoice notification events.
const (
	InvoiceOverdue         = domain.InvoiceOverdue
	InvoicePaymentReceived = domain.InvoicePaymentReceived
)

// SetNotifier lets payments and overdue invoices reach the people who look
// after invoices.
func (m *Module) SetNotifier(notifier InvoiceNotifier) {
	m.service.SetNotifier(notifier)
}

// RegisterJobs sends overdue notices once a day.
func (m *Module) RegisterJobs(_ context.Context, registry *platformjobs.Registry) {
	if registry == nil {
		return
	}
	_ = registry.Register(platformjobs.Job{
		Name:        "finance.invoice_overdue_notices",
		Description: "Tell the people who look after invoices when one is overdue: the day after, a week after and a month after.",
		Schedule:    platformjobs.ScheduleFromEnv("FINANCE_OVERDUE_NOTICE_SCHEDULE", "7 6 * * *"),
		Handler:     m.service.SendOverdueNotices,
	})
}

type BillableTimeReader = application.BillableTimeReader

func NewModule(ctx context.Context, db *sql.DB) *Module {
	sendInvoiceEmail := func(ctx context.Context, invoice domain.Invoice) error {
		subject := fmt.Sprintf("Invoice %s from rtylr", invoice.InvoiceNumber)
		return email.EnqueueTemplate(ctx, db, email.PriorityHigh, invoice.ClientEmail, subject, email.TemplateInvoice, email.InvoiceData{
			Subject:       subject,
			CustomerName:  invoice.ClientName,
			InvoiceNumber: invoice.InvoiceNumber,
			Amount:        fmt.Sprintf("%.2f %s", invoice.Total, invoice.Currency),
			DueDate:       invoice.DueDate.Format("2006-01-02"),
		})
	}
	repo := moduleinfra.NewRepository(db)
	return &Module{
		service:   application.NewService(repo, sendInvoiceEmail).WithCustomerPayments(repo),
		register:  application.NewRegisterService(repo),
		posCharge: application.NewPOSChargeService(repo),
		account:   repo,
	}
}

func (m *Module) RegisterAPI(mux *http.ServeMux) {
	if err := financereportv1.RegisterReportServiceServer(
		api.NewReportAPI(m.service),
		financereportv1.WithMux(mux),
	); err != nil {
		panic(fmt.Errorf("register finance report service: %w", err))
	}

	if err := financeinvoicesv1.RegisterInvoicesServiceServer(
		api.NewInvoicesAPI(m.service),
		financeinvoicesv1.WithMux(mux),
	); err != nil {
		panic(fmt.Errorf("register finance invoices service: %w", err))
	}

	if err := financeinvoicespaymentsv1.RegisterInvoicePaymentServiceServer(
		api.NewInvoicePaymentAPI(m.service),
		financeinvoicespaymentsv1.WithMux(mux),
	); err != nil {
		panic(fmt.Errorf("register finance invoice payment service: %w", err))
	}

	if err := financedashboardv1.RegisterDashboardServiceServer(
		api.NewDashboardAPI(m.service),
		financedashboardv1.WithMux(mux),
	); err != nil {
		panic(fmt.Errorf("register finance dashboard service: %w", err))
	}

	if err := posinvoicev1.RegisterInvoiceServiceServer(
		&api.POSInvoiceAPI{Service: m.register, Gate: m.gate},
		posinvoicev1.WithMux(mux),
	); err != nil {
		panic(fmt.Errorf("register POS invoice service: %w", err))
	}
}

// WithRegisterGate lets the POS Register list a customer's open invoices
// under Use the Register, checked against the PIN employee when the till
// sends their token.
func (m *Module) WithRegisterGate(gate *posoperator.Gate) *Module {
	m.gate = gate
	return m
}

func (m *Module) GetAnonymousRoutes() []string {
	return []string{}
}

// SetCustomerSnapshotProvider connects invoice creation to the customers
// module through the port invoices owns (#840). customers implements it; no
// package imports the other.
func (m *Module) SetCustomerSnapshotProvider(p application.CustomerSnapshotProvider) {
	m.service.SetCustomerSnapshotProvider(p)
	m.posCharge.SetCustomerSnapshotProvider(p)
}

// ChargePOSOrder records what a customer owes for a POS order put on their
// account, as an invoice for them. It is idempotent per order.
func (m *Module) ChargePOSOrder(ctx context.Context, businessID, orderID int64, charge poscontract.ChargedOrder) error {
	return m.posCharge.ChargePOSOrder(ctx, businessID, orderID, charge)
}

var _ poscontract.CustomerPaymentApplier = (*Module)(nil)

// ApplyCustomerPayment applies money a customer paid at a till to their
// invoices. It is Finance's side of a Register customer payment.
func (m *Module) ApplyCustomerPayment(ctx context.Context, businessID int64, p poscontract.CustomerPayment) (poscontract.CustomerPaymentResult, error) {
	app, err := m.service.ApplyCustomerPayment(ctx, businessID, application.CustomerPaymentRequest{
		CustomerID: p.CustomerID, Amount: p.Amount, Currency: p.Currency, Method: p.Method,
		Reference: p.Reference, PaidOn: p.PaidOn, InvoiceIDs: p.InvoiceIDs, RecordedBy: p.RecordedBy,
	})
	switch {
	case errors.Is(err, domain.ErrCustomerPaymentInvalid):
		return poscontract.CustomerPaymentResult{}, poscontract.ErrCustomerPaymentInvalid
	case errors.Is(err, domain.ErrCustomerPaymentInvoice):
		return poscontract.CustomerPaymentResult{}, poscontract.ErrCustomerPaymentInvoice
	case errors.Is(err, domain.ErrCustomerPaymentReferenceTaken):
		return poscontract.CustomerPaymentResult{}, poscontract.ErrCustomerPaymentReferenceTaken
	case err != nil:
		return poscontract.CustomerPaymentResult{}, err
	}
	result := poscontract.CustomerPaymentResult{Unapplied: app.Unapplied.String()}
	var applied money.Amount
	for _, share := range app.Shares {
		applied += share.Amount
		result.Lines = append(result.Lines, poscontract.CustomerPaymentLine{InvoiceID: share.InvoiceID, Amount: share.Amount.String()})
	}
	result.Applied = applied.String()
	return result, nil
}

var _ poscontract.CustomerAccountReader = (*Module)(nil)

// CustomerAccount reads what a customer was charged and paid, for the
// statement a till shows them.
func (m *Module) CustomerAccount(ctx context.Context, businessID, customerID int64, period poscontract.CustomerAccountPeriod) (poscontract.CustomerAccount, error) {
	return m.account.CustomerAccount(ctx, businessID, customerID, period)
}

// DispatchEvent turns a POS order put on a customer's account into its
// invoice, for any order the POS could not charge at the time of the sale.
func (m *Module) DispatchEvent(ctx context.Context, event eventbus.Event) error {
	if event.Type != poscontract.OrderChargedToAccountType {
		return nil
	}
	if event.SubjectType != "pos_order" || event.BusinessID <= 0 || event.SubjectID <= 0 {
		return fmt.Errorf("POS account charge %d has an unexpected subject %q %d", event.ID, event.SubjectType, event.SubjectID)
	}
	var charge poscontract.ChargedOrder
	if err := eventbus.DecodePayload(event.Payload, &charge); err != nil {
		return fmt.Errorf("decode POS account charge %d: %w", event.ID, err)
	}
	return m.posCharge.ChargePOSOrder(ctx, event.BusinessID, event.SubjectID, charge)
}

// SetProjectReferenceReader connects invoice project tags to the flow module
// through the port invoices owns, so a tag is verified against the caller's
// business. flow implements it; no package imports the other.
func (m *Module) SetProjectReferenceReader(r application.ProjectReferenceReader) {
	m.service.SetProjectReferenceReader(r)
}

func (m *Module) SetBillableTimeReader(reader application.BillableTimeReader) {
	m.service.SetBillableTimeReader(reader)
}

func (m *Module) InvoiceExists(ctx context.Context, businessID, invoiceID int64) (bool, error) {
	return m.service.InvoiceExists(ctx, businessID, invoiceID)
}
