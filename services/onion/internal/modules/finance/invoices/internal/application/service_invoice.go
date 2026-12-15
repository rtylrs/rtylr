package application

import (
	"context"
	"fmt"
	"strings"
	"time"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/finance/invoices/internal/domain"
	"github.com/voxire/onion/internal/platform/cache/cacher"
	cacheKeys "github.com/voxire/onion/internal/platform/cache/keys"
	"github.com/voxire/onion/internal/platform/logger"
)

func (s *Service) UpdateInvoice(ctx context.Context, businessID, invoiceID int64, input domain.InvoiceUpdateInput) (*domain.Invoice, error) {
	defer invalidateInvoicesScope(ctx, businessID)
	existing, err := s.repo.GetInvoiceByID(ctx, businessID, invoiceID)
	if err != nil {
		return nil, err
	}
	if existing.Status != domain.StatusDraft {
		return nil, domain.ErrInvoiceNotDraft
	}

	// Optional re-link on a draft: verify like create, snapshot when present,
	// and keep the existing link when the field is absent.
	var newCustomerID *int64
	if input.CustomerID != nil {
		name, email, address, snapErr := s.resolveCustomerSnapshot(ctx, businessID, *input.CustomerID)
		if snapErr != nil {
			return nil, snapErr
		}
		newCustomerID = input.CustomerID
		input.ClientName = name
		input.ClientEmail = email
		if address != "" {
			input.ClientAddress = address
		}
	} else {
		newCustomerID = existing.CustomerID
	}

	// Same three states as the contract: absent keeps the tag, 0 clears it,
	// and a new id is verified against the business before it is stored.
	newProjectID := existing.ProjectID
	if input.ProjectID != nil {
		if err := s.verifyProject(ctx, businessID, *input.ProjectID); err != nil {
			return nil, err
		}
		newProjectID = projectLink(*input.ProjectID)
	}

	issueDate, err := time.Parse("2006-01-02", input.IssueDate)
	if err != nil {
		return nil, err
	}

	dueDate, err := time.Parse("2006-01-02", input.DueDate)
	if err != nil {
		return nil, err
	}

	if dueDate.Before(issueDate) {
		return nil, domain.ErrInvalidInvoiceDate
	}

	// Same money path as create, so a re-priced draft cannot diverge from the
	// totals it was created with. See money.go for the order of operations.
	discountType := input.DiscountType
	if discountType == "" {
		discountType = "fixed"
	}

	totals, err := computeInvoiceTotals(input.Items, input.TaxRate, discountType, input.DiscountValue)
	if err != nil {
		return nil, err
	}

	items := make([]domain.InvoiceItem, 0, len(input.Items))

	for i, itemInput := range input.Items {
		unit := itemInput.Unit
		if unit == "" {
			unit = "unit"
		}

		items = append(items, domain.InvoiceItem{
			InvoiceID:   invoiceID,
			Description: itemInput.Description,
			Quantity:    itemInput.Quantity,
			Unit:        unit,
			UnitPrice:   itemInput.UnitPrice,
			TaxRate:     itemInput.TaxRate,
			DiscountPct: itemInput.DiscountPct,
			Total:       totals.LineTotal(i),
			SortOrder:   i,
		})
	}

	currency := input.Currency
	if currency == "" {
		currency = "USD"
	}

	existing.ClientName = input.ClientName
	existing.ClientEmail = input.ClientEmail
	existing.ClientAddress = input.ClientAddress
	existing.ClientTaxID = input.ClientTaxID
	existing.CustomerID = newCustomerID
	existing.ProjectID = newProjectID
	existing.IssueDate = issueDate
	existing.DueDate = dueDate
	existing.Currency = currency
	existing.Subtotal = totals.Subtotal
	existing.DiscountType = discountType
	existing.DiscountValue = input.DiscountValue
	existing.DiscountAmount = totals.DiscountAmount
	existing.TaxRate = input.TaxRate
	existing.TaxAmount = totals.TaxAmount
	existing.Total = totals.Total
	existing.AmountDue = roundMoney(totals.Total - existing.AmountPaid)
	existing.Notes = input.Notes
	existing.Terms = input.Terms

	if err := s.repo.UpdateInvoiceWithItems(ctx, businessID, *existing, items); err != nil {
		return nil, err
	}

	existing.Items = items

	return existing, nil
}

// UpdateInvoiceStatus applies a status-only change. "paid" and "partial" are
// derived from money and are refused here: only RecordPayment computes them,
// under a row lock, in integer cents. Accepting them would move the same
// amount out of receivables and into revenue with nothing collected.
func (s *Service) UpdateInvoiceStatus(ctx context.Context, businessID, invoiceID int64, status string) error {
	defer invalidateInvoicesScope(ctx, businessID)
	// Checked before the read so a money-derived or unknown status is a bad
	// request whatever state the invoice is in, and so no write is attempted.
	if err := domain.ValidateSettableInvoiceStatus(status); err != nil {
		return err
	}
	existing, err := s.repo.GetInvoiceByID(ctx, businessID, invoiceID)
	if err != nil {
		return err
	}
	if err := domain.CanTransitionInvoiceStatus(existing.Status, status); err != nil {
		return err
	}
	if err := s.repo.UpdateInvoiceStatus(ctx, businessID, invoiceID, status); err != nil {
		return err
	}
	if domain.IsTerminal(status) {
		// A paid, voided or cancelled invoice is no longer overdue.
		s.resolveOverdue(ctx, businessID, invoiceID)
	}
	return nil
}

// SetInvoiceProject sets the Work project an invoice bills, or clears it when
// projectID is 0, in any status except cancelled and void. UpdateInvoice stays
// draft-only because it rewrites the billed document; this writes the tag
// alone, so a sent or paid invoice can still be counted toward its project.
// The project is verified against the business exactly as on create.
func (s *Service) SetInvoiceProject(ctx context.Context, businessID, invoiceID, projectID int64) (*domain.Invoice, error) {
	defer invalidateInvoicesScope(ctx, businessID)
	if err := s.verifyProject(ctx, businessID, projectID); err != nil {
		return nil, err
	}
	if err := s.repo.SetInvoiceProject(ctx, businessID, invoiceID, projectLink(projectID)); err != nil {
		return nil, err
	}
	// Invoices publish no audit facts (the activity feed takes none from
	// finance), so this line is the trail of each re-tag.
	logger.Ctx(ctx).Info("invoice project set",
		logger.Any("business_id", businessID), logger.Any("invoice_id", invoiceID), logger.Any("project_id", projectID))
	return s.GetInvoice(ctx, businessID, invoiceID)
}

func (s *Service) SendInvoice(ctx context.Context, businessID, invoiceID int64) error {
	defer invalidateInvoicesScope(ctx, businessID)
	inv, err := s.GetInvoice(ctx, businessID, invoiceID)
	if err != nil {
		return err
	}

	if err := s.repo.UpdateInvoiceStatus(ctx, businessID, invoiceID, "sent"); err != nil {
		return err
	}

	if inv.ClientEmail != "" && s.sendInvoiceEmail != nil {
		if enqErr := s.sendInvoiceEmail(ctx, *inv); enqErr != nil {
			logger.Ctx(ctx).Error("failed to enqueue invoice email", logger.Error(enqErr))
			return enqErr
		}
	}

	return nil
}

func (s *Service) DeleteInvoice(ctx context.Context, businessID, invoiceID int64) error {
	defer invalidateInvoicesScope(ctx, businessID)
	if err := s.repo.DeleteInvoice(ctx, businessID, invoiceID); err != nil {
		return err
	}
	s.resolveOverdue(ctx, businessID, invoiceID)
	return nil
}

// ---------------------------------------------------------------------------
// Payments
// ---------------------------------------------------------------------------

func (s *Service) RecordPayment(ctx context.Context, businessID int64, input domain.PaymentInput) (*domain.Payment, error) {
	defer invalidateInvoicesScope(ctx, businessID)

	if input.Amount <= 0 {
		return nil, domain.ErrInvalidPaymentAmount
	}
	// Till payments are found by their reference, so no payment recorded by
	// hand may take one.
	if strings.HasPrefix(strings.ToLower(strings.TrimSpace(input.Reference)), poscontract.CustomerPaymentReferencePrefix) {
		return nil, domain.ErrReservedPaymentReference
	}

	if _, err := time.Parse("2006-01-02", input.PaymentDate); err != nil {
		logger.Ctx(ctx).Error("Failed to parse payment date", logger.Error(err))

		return nil, err
	}
	payment, err := s.repo.RecordPayment(ctx, businessID, input)
	if err != nil {
		return nil, err
	}
	s.announcePayment(ctx, businessID, *payment, input.RecordedBy)
	return payment, nil
}

// ---------------------------------------------------------------------------
// Expenses
// ---------------------------------------------------------------------------

func (s *Service) ListExpenses(ctx context.Context, businessID, categoryID int64, search, dateFrom, dateTo string, page, pageSize int64) ([]domain.Expense, bool, error) {
	limit, offset := paginateInvoices(page, pageSize)
	key := cacheKeys.Scoped(invoicesScope, businessID, fmt.Sprintf("expenses|c=%d|q=%s|f=%s|t=%s|p=%d|ps=%d", categoryID, search, dateFrom, dateTo, page, pageSize))
	rows, err := cacher.Of[[]domain.Expense]().GetOrComputeSingle(ctx, key+"|domain=v2",
		func(ctx context.Context) ([]domain.Expense, error) {
			return s.repo.ListExpenses(ctx, businessID, categoryID, search, dateFrom, dateTo, limit+1, offset)
		},
		cacher.WithExpiry(ctx, invoicesTTL),
	)
	if err != nil {
		return nil, false, err
	}
	hasMore := len(rows) > limit
	if hasMore {
		rows = rows[:limit]
	}
	return rows, hasMore, nil
}
