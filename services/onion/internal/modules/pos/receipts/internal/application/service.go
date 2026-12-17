package application

import (
	"context"
	"fmt"
	"time"

	"github.com/voxire/onion/internal/modules/pos/receipts/internal/domain"
	"github.com/voxire/onion/internal/platform/cache/cacher"
	cacheKeys "github.com/voxire/onion/internal/platform/cache/keys"
	emailPkg "github.com/voxire/onion/internal/platform/email"
)

// Receipts are effectively immutable once printed/paid; cache aggressively.
// Past-date list queries piggyback on the orders namespace so any order/
// refund mutation can invalidate them via OrderPrefix.
const receiptsCacheTTL = 5 * time.Minute

type repository interface {
	List(ctx context.Context, businessID int64, dateFrom, dateTo string) ([]domain.Receipt, error)
	Get(ctx context.Context, businessID, id int64) (*domain.Receipt, error)
}

type Service struct {
	repo repository
	send func(ctx context.Context, params emailPkg.SendParams) (string, error)
}

func NewService(_ context.Context, repo repository) *Service {
	return &Service{repo: repo, send: emailPkg.Send}
}

func (s *Service) List(ctx context.Context, businessID int64, dateFrom, dateTo string) ([]domain.Receipt, error) {
	key := fmt.Sprintf("%s|receipts|f=%s|t=%s", cacheKeys.OrdersList(businessID), dateFrom, dateTo)
	return cacher.Of[[]domain.Receipt]().GetOrComputeSingle(ctx, key+"|domain=v3",
		func(ctx context.Context) ([]domain.Receipt, error) {
			return s.repo.List(ctx, businessID, dateFrom, dateTo)
		},
		cacher.WithExpiry(ctx, receiptsCacheTTL),
	)
}

func (s *Service) Get(ctx context.Context, businessID, id int64) (*domain.Receipt, error) {
	key := fmt.Sprintf("%s|receipt=%d", cacheKeys.OrdersList(businessID), id)
	return cacher.Of[*domain.Receipt]().GetOrComputeSingle(ctx, key+"|domain=v3",
		func(ctx context.Context) (*domain.Receipt, error) {
			return s.repo.Get(ctx, businessID, id)
		},
		cacher.WithExpiry(ctx, receiptsCacheTTL),
	)
}

// EmailReceipt emails a previously-generated receipt to the provided address.
// Returns ErrReceiptNotFound when the receipt does not exist or is not owned by businessID.
func (s *Service) EmailReceipt(ctx context.Context, businessID, id int64, toEmail string) error {
	receipt, err := s.repo.Get(ctx, businessID, id)
	if err != nil {
		return err
	}

	subject := "Your receipt for order " + receipt.OrderNumber
	payment := paymentLine(*receipt)
	html := fmt.Sprintf(
		"<p>Hello %s,</p><p>Thank you for your order <strong>%s</strong>.</p>"+
			"<p>Total: <strong>%.2f</strong></p>"+
			"<p>%s</p>",
		receipt.CustomerName, receipt.OrderNumber, receipt.Total, payment,
	)
	text := fmt.Sprintf(
		"Receipt for order %s\nTotal: %.2f\n%s\n",
		receipt.OrderNumber, receipt.Total, payment,
	)

	_, sendErr := s.send(ctx, emailPkg.SendParams{
		To:      []string{toEmail},
		Subject: subject,
		HTML:    html,
		Text:    text,
	})
	return sendErr
}

// paymentLine is the sentence of the email that says what has been paid.
func paymentLine(r domain.Receipt) string {
	const notPaid = "This order is not paid yet."
	switch r.PaymentStatus {
	case domain.PaymentStatusPaid:
	case domain.PaymentStatusRefunded:
		return "This order was refunded."
	case domain.PaymentStatusPartial:
		if r.AmountKept() == 0 {
			return notPaid
		}
		return fmt.Sprintf("This order is partly paid. Paid so far: %.2f. Left to pay: %.2f.", r.AmountKept(), r.BalanceDue())
	default:
		return notPaid
	}

	line := "Paid"
	if r.PaymentMethod == domain.PaymentMethodOnAccount {
		line = "Put on your account"
	}
	if r.PaidAtRecorded {
		line += " on " + r.PaidAt.Format("2006-01-02 15:04")
	}
	// An order paid online keeps the default cash method with no amount recorded.
	cashNotTaken := r.PaymentMethod == domain.PaymentMethodCash && r.AmountPaid == 0
	if r.PaymentMethod != domain.PaymentMethodOnAccount && !cashNotTaken {
		line += " via " + r.PaymentMethod
	}
	return line + "."
}
