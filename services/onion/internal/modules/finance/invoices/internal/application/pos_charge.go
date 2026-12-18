package application

import (
	"context"
	"errors"
	"fmt"
	"strconv"
	"time"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/finance/invoices/internal/domain"
	"github.com/voxire/onion/internal/platform/money"
)

// SourcePOSOrder marks an invoice made from a POS order put on a customer's
// account.
const SourcePOSOrder = "pos_order"

// posTabTermDays is how long a customer has to pay an order put on their
// account. A Dash setting replaces it in the settings phase.
const posTabTermDays = 30

type posChargeRepository interface {
	InvoiceIDBySource(ctx context.Context, businessID int64, sourceType string, sourceID int64) (int64, error)
	CreateInvoiceWithItems(ctx context.Context, businessID int64, inv domain.Invoice, items []domain.InvoiceItem) (domain.Invoice, error)
}

// POSChargeService turns a POS order put on a customer's account into an
// invoice for that customer, so what the customer owes lives in Finance with
// every other receivable.
type POSChargeService struct {
	repo      posChargeRepository
	customers CustomerSnapshotProvider
}

func NewPOSChargeService(repo posChargeRepository) *POSChargeService {
	return &POSChargeService{repo: repo}
}

// SetCustomerSnapshotProvider wires the customers module implementation.
func (s *POSChargeService) SetCustomerSnapshotProvider(p CustomerSnapshotProvider) {
	if p != nil {
		s.customers = p
	}
}

// ChargePOSOrder creates the order's invoice, already sent, with the amounts
// the till charged. It does nothing when the order already has one, so the
// POS and the order's fact can both deliver the same charge.
func (s *POSChargeService) ChargePOSOrder(ctx context.Context, businessID, orderID int64, charge poscontract.ChargedOrder) error {
	if businessID <= 0 || orderID <= 0 {
		return fmt.Errorf("%w: business and order are required", domain.ErrInvalidInvoiceAmounts)
	}
	if _, err := s.repo.InvoiceIDBySource(ctx, businessID, SourcePOSOrder, orderID); err == nil {
		return nil
	} else if !errors.Is(err, domain.ErrInvoiceNotFound) {
		return err
	}
	if s.customers == nil {
		return ErrCustomerVerificationUnavailable
	}
	if charge.CustomerID <= 0 {
		return fmt.Errorf("%w: order %d has no customer", ErrCustomerNotFound, orderID)
	}
	name, email, address, err := s.customers.CustomerSnapshot(ctx, businessID, charge.CustomerID)
	if err != nil {
		return fmt.Errorf("%w: %d: %v", ErrCustomerNotFound, charge.CustomerID, err)
	}
	inv, items, err := posChargeInvoice(orderID, charge)
	if err != nil {
		return err
	}
	inv.OwnerID = businessID
	inv.ClientName, inv.ClientEmail, inv.ClientAddress = name, email, address
	customerID := charge.CustomerID
	inv.CustomerID = &customerID

	defer invalidateInvoicesScope(ctx, businessID)
	if _, err := s.repo.CreateInvoiceWithItems(ctx, businessID, inv, items); err != nil && !errors.Is(err, domain.ErrInvoiceSourceExists) {
		return err
	}
	return nil
}

// posChargeInvoice maps the charge onto an invoice. The till already worked
// out the discount, tax and total, so they are copied, never recomputed: what
// the customer owes is exactly what the till charged.
func posChargeInvoice(orderID int64, charge poscontract.ChargedOrder) (domain.Invoice, []domain.InvoiceItem, error) {
	issued, err := time.Parse(time.DateOnly, charge.ChargedOn)
	if err != nil {
		return domain.Invoice{}, nil, fmt.Errorf("%w: charge date %q", domain.ErrInvalidInvoiceAmounts, charge.ChargedOn)
	}
	amounts := make([]float64, 4)
	for i, raw := range []string{charge.Subtotal, charge.DiscountAmount, charge.TaxAmount, charge.Total} {
		if raw == "" {
			raw = "0"
		}
		amount, err := money.FromString(raw)
		if err != nil || amount < 0 {
			return domain.Invoice{}, nil, fmt.Errorf("%w: amount %q", domain.ErrInvalidInvoiceAmounts, raw)
		}
		amounts[i] = amount.Float64()
	}
	if amounts[3] <= 0 {
		return domain.Invoice{}, nil, fmt.Errorf("%w: order total must be above zero", domain.ErrInvalidInvoiceAmounts)
	}
	items := make([]domain.InvoiceItem, 0, len(charge.Lines))
	for i, line := range charge.Lines {
		quantity, qerr := strconv.ParseFloat(line.Quantity, 64)
		unitPrice, perr := money.FromString(line.UnitPrice)
		total, terr := money.FromString(line.Total)
		if qerr != nil || perr != nil || terr != nil {
			return domain.Invoice{}, nil, fmt.Errorf("%w: line %d", domain.ErrInvalidInvoiceAmounts, i+1)
		}
		items = append(items, domain.InvoiceItem{
			Description: line.Description,
			Quantity:    quantity,
			Unit:        "unit",
			UnitPrice:   unitPrice.Float64(),
			Total:       total.Float64(),
			SortOrder:   i,
		})
	}
	currency := charge.Currency
	if currency == "" {
		currency = "USD"
	}
	return domain.Invoice{
		Status:         domain.StatusSent,
		IssueDate:      issued,
		DueDate:        issued.AddDate(0, 0, posTabTermDays),
		Currency:       currency,
		Subtotal:       amounts[0],
		DiscountType:   "fixed",
		DiscountValue:  amounts[1],
		DiscountAmount: amounts[1],
		TaxAmount:      amounts[2],
		Total:          amounts[3],
		AmountDue:      amounts[3],
		Notes:          "POS order " + charge.OrderNumber,
		SourceType:     SourcePOSOrder,
		SourceID:       orderID,
	}, items, nil
}
