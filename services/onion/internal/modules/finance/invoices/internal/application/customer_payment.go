package application

import (
	"context"
	"errors"
	"regexp"
	"strings"
	"time"

	"github.com/voxire/onion/internal/modules/finance/invoices/internal/domain"
	"github.com/voxire/onion/internal/platform/money"
)

// maxCustomerPaymentInvoices bounds how many invoices one till payment may pick.
const maxCustomerPaymentInvoices = 100

var (
	currencyCode                = regexp.MustCompile(`^[A-Z]{3}$`)
	errCustomerPaymentsNotWired = errors.New("customer payments are not wired")
)

type customerPaymentRepository interface {
	ApplyCustomerPayment(ctx context.Context, businessID int64, in domain.CustomerPaymentInput) (domain.CustomerPaymentApplication, error)
}

// WithCustomerPayments lets the service apply till payments to a customer's
// invoices.
func (s *Service) WithCustomerPayments(repo customerPaymentRepository) *Service {
	s.customerPayments = repo
	return s
}

// CustomerPaymentRequest is a till payment as another module sends it.
type CustomerPaymentRequest struct {
	CustomerID int64
	Amount     string
	Currency   string
	Method     string
	Reference  string
	PaidOn     string
	InvoiceIDs []int64
	RecordedBy int64
}

// ApplyCustomerPayment applies a customer's till payment to their invoices and
// tells the invoices' owners, once, about each payment it recorded.
func (s *Service) ApplyCustomerPayment(ctx context.Context, businessID int64, req CustomerPaymentRequest) (domain.CustomerPaymentApplication, error) {
	if s.customerPayments == nil {
		return domain.CustomerPaymentApplication{}, errCustomerPaymentsNotWired
	}
	in, err := customerPaymentInput(req)
	if err != nil {
		return domain.CustomerPaymentApplication{}, err
	}
	app, err := s.customerPayments.ApplyCustomerPayment(ctx, businessID, in)
	if err != nil {
		return domain.CustomerPaymentApplication{}, err
	}
	if app.Replayed || len(app.Payments) == 0 {
		return app, nil
	}
	invalidateInvoicesScope(ctx, businessID)
	for _, p := range app.Payments {
		s.announcePayment(ctx, businessID, p, req.RecordedBy)
	}
	return app, nil
}

// customerPaymentInput checks a till payment before anything is locked.
func customerPaymentInput(req CustomerPaymentRequest) (domain.CustomerPaymentInput, error) {
	amount, err := money.FromString(req.Amount)
	reference := strings.TrimSpace(req.Reference)
	if err != nil || amount <= 0 || req.CustomerID <= 0 ||
		!currencyCode.MatchString(req.Currency) ||
		!domain.CustomerPaymentMethods[req.Method] ||
		reference == "" || len(reference) > 255 ||
		len(req.InvoiceIDs) > maxCustomerPaymentInvoices {
		return domain.CustomerPaymentInput{}, domain.ErrCustomerPaymentInvalid
	}
	if _, err := time.Parse(time.DateOnly, req.PaidOn); err != nil {
		return domain.CustomerPaymentInput{}, domain.ErrCustomerPaymentInvalid
	}
	for _, id := range req.InvoiceIDs {
		if id <= 0 {
			return domain.CustomerPaymentInput{}, domain.ErrCustomerPaymentInvalid
		}
	}
	return domain.CustomerPaymentInput{
		CustomerID: req.CustomerID, Amount: amount, Currency: req.Currency, Method: req.Method,
		Reference: reference, PaidOn: req.PaidOn, InvoiceIDs: req.InvoiceIDs,
	}, nil
}
