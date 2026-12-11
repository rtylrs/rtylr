package application

import (
	"context"
	"strconv"
	"strings"
	"time"

	"github.com/voxire/onion/internal/modules/finance/invoices/internal/domain"
	"github.com/voxire/onion/internal/platform/logger"
)

// SetNotifier lets payments and overdue invoices reach the people who look
// after invoices. Without one, invoices work as before and tell nobody.
func (s *Service) SetNotifier(notifier domain.InvoiceNotifier) { s.notifier = notifier }

// SetClock replaces the service's clock, for tests of the overdue notices.
func (s *Service) SetClock(now func() time.Time) { s.now = now }

func (s *Service) clock() time.Time {
	if s.now != nil {
		return s.now()
	}
	return time.Now()
}

// amountText writes money for a notice as "1250.00 USD"; the reader's
// language formats it.
func amountText(amount float64, currency string) string {
	return strings.TrimSpace(strconv.FormatFloat(amount, 'f', 2, 64) + " " + currency)
}

// announcePayment tells the people who look after invoices that a payment was
// recorded, and clears the overdue notice once nothing is left to pay.
func (s *Service) announcePayment(ctx context.Context, businessID int64, payment domain.Payment, recordedBy int64) {
	if s.notifier == nil {
		return
	}
	inv, err := s.repo.GetInvoiceByID(ctx, businessID, payment.InvoiceID)
	if err != nil || inv == nil {
		logger.Ctx(ctx).Error("invoices: failed to read a paid invoice", logger.Any("invoice_id", payment.InvoiceID), logger.Error(err))
		return
	}
	if inv.AmountDue <= 0 {
		s.resolveOverdue(ctx, businessID, inv.ID)
	}
	currency := payment.Currency
	if currency == "" {
		currency = inv.Currency
	}
	s.notify(ctx, domain.InvoiceNotice{
		BusinessID: businessID,
		ActorID:    recordedBy,
		InvoiceID:  inv.ID,
		CreatedBy:  inv.CreatedBy,
		Event:      domain.InvoicePaymentReceived,
		Number:     inv.InvoiceNumber,
		Client:     inv.ClientName,
		Amount:     amountText(payment.Amount, currency),
		PaymentID:  payment.ID,
	})
}

// SendOverdueNotices sends each open invoice's overdue notice the day after
// its due date, a week after and a month after, once each. An invoice is
// claimed before its notice goes out, so overlapping runs never send twice.
func (s *Service) SendOverdueNotices(ctx context.Context) error {
	if s.notifier == nil {
		return nil
	}
	today := s.clock().UTC().Truncate(24 * time.Hour)
	oldest := today.AddDate(0, 0, -domain.OverdueLookback)
	newest := today.AddDate(0, 0, -1)
	candidates, err := s.repo.ListOverdueNoticeCandidates(ctx, oldest, newest)
	if err != nil {
		return err
	}
	sent := 0
	for _, c := range candidates {
		due := time.Date(c.DueDate.Year(), c.DueDate.Month(), c.DueDate.Day(), 0, 0, 0, 0, time.UTC)
		stage := domain.OverdueStage(int(today.Sub(due).Hours() / 24))
		if stage <= c.Stage {
			continue
		}
		claimed, err := s.repo.ClaimOverdueNotice(ctx, c.BusinessID, c.ID, stage)
		if err != nil {
			return err
		}
		if !claimed {
			continue
		}
		// The new notice replaces the one before it.
		s.resolveOverdue(ctx, c.BusinessID, c.ID)
		amount, _ := strconv.ParseFloat(c.AmountDue, 64)
		s.notify(ctx, domain.InvoiceNotice{
			BusinessID:  c.BusinessID,
			InvoiceID:   c.ID,
			CreatedBy:   c.CreatedBy,
			Event:       domain.InvoiceOverdue,
			Number:      c.Number,
			Client:      c.Client,
			Amount:      amountText(amount, c.Currency),
			Stage:       stage,
			NeedsAction: true,
		})
		sent++
	}
	if sent > 0 {
		logger.Ctx(ctx).Info("invoices: overdue notices sent", logger.Int("count", sent))
	}
	return nil
}

func (s *Service) resolveOverdue(ctx context.Context, businessID, invoiceID int64) {
	if s.notifier == nil {
		return
	}
	if err := s.notifier.Resolve(ctx, businessID, invoiceID); err != nil {
		logger.Ctx(ctx).Error("invoices: failed to clear an overdue notice", logger.Any("invoice_id", invoiceID), logger.Error(err))
	}
}

// notify never fails the invoice change it reports.
func (s *Service) notify(ctx context.Context, notice domain.InvoiceNotice) {
	if err := s.notifier.Notify(ctx, notice); err != nil {
		logger.Ctx(ctx).Error("invoices: failed to notify", logger.String("event", notice.Event), logger.Any("invoice_id", notice.InvoiceID), logger.Error(err))
	}
}
