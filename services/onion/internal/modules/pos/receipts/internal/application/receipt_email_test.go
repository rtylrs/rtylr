package application

import (
	"context"
	"strings"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/pos/receipts/internal/domain"
	emailPkg "github.com/voxire/onion/internal/platform/email"
)

// emailFor runs EmailReceipt and returns the message instead of sending it.
func emailFor(t *testing.T, receipt domain.Receipt) emailPkg.SendParams {
	t.Helper()
	var sent []emailPkg.SendParams
	s := &Service{
		repo: &mockRepo{receipt: &receipt},
		send: func(_ context.Context, params emailPkg.SendParams) (string, error) {
			sent = append(sent, params)
			return "test", nil
		},
	}
	if err := s.EmailReceipt(context.Background(), 1, receipt.ID, "guest@example.com"); err != nil {
		t.Fatalf("EmailReceipt: %v", err)
	}
	if len(sent) != 1 {
		t.Fatalf("expected one email, got %d", len(sent))
	}
	return sent[0]
}

func TestEmailReceipt_SaysWhetherTheOrderIsPaid(t *testing.T) {
	date := time.Date(2026, 12, 17, 10, 30, 0, 0, time.UTC)
	tests := []struct {
		name    string
		receipt domain.Receipt
		want    []string
		never   []string
	}{
		{
			name: "unpaid order with the default cash method",
			receipt: domain.Receipt{
				PaymentMethod: "cash", PaymentStatus: domain.PaymentStatusUnpaid, PaidAt: date,
			},
			want:  []string{"not paid yet"},
			never: []string{"Paid on", "cash", "2026-12-17"},
		},
		{
			name: "partly paid order",
			receipt: domain.Receipt{
				PaymentMethod: "cash", PaymentStatus: domain.PaymentStatusPartial,
				AmountPaid: 25, ChangeDue: 5, PaidAt: date,
			},
			want:  []string{"partly paid", "20.00", "30.50"},
			never: []string{"Paid on", "25.00", "2026-12-17"},
		},
		{
			name: "partly paid order with no money recorded",
			receipt: domain.Receipt{
				PaymentMethod: "cash", PaymentStatus: domain.PaymentStatusPartial, PaidAt: date,
			},
			want:  []string{"not paid yet"},
			never: []string{"partly", "cash"},
		},
		{
			name: "order paid in cash with change",
			receipt: domain.Receipt{
				PaymentMethod: "cash", PaymentStatus: domain.PaymentStatusPaid,
				AmountPaid: 60, ChangeDue: 9.5, PaidAt: date, PaidAtRecorded: true,
			},
			want:  []string{"Paid on 2026-12-17 10:30 via cash"},
			never: []string{"not paid", "60.00"},
		},
		{
			name: "paid order with no payment date",
			receipt: domain.Receipt{
				PaymentMethod: "card", PaymentStatus: domain.PaymentStatusPaid,
				AmountPaid: 50.5, PaidAt: date,
			},
			want:  []string{"Paid via card."},
			never: []string{"2026-12-17"},
		},
		{
			name: "order paid online, which leaves the default cash method",
			receipt: domain.Receipt{
				PaymentMethod: "cash", PaymentStatus: domain.PaymentStatusPaid, PaidAt: date, PaidAtRecorded: true,
			},
			want:  []string{"Paid on 2026-12-17 10:30."},
			never: []string{"cash"},
		},
		{
			name: "order put on account",
			receipt: domain.Receipt{
				PaymentMethod: "on_account", PaymentStatus: domain.PaymentStatusPaid, PaidAt: date, PaidAtRecorded: true,
			},
			want:  []string{"Put on your account on 2026-12-17 10:30."},
			never: []string{"Paid", "on_account"},
		},
		{
			name: "refunded order",
			receipt: domain.Receipt{
				PaymentMethod: "cash", PaymentStatus: domain.PaymentStatusRefunded,
				AmountPaid: 50.5, PaidAt: date, PaidAtRecorded: true,
			},
			want:  []string{"refunded"},
			never: []string{"Paid on", "2026-12-17"},
		},
	}
	for _, tt := range tests {
		t.Run(tt.name, func(t *testing.T) {
			tt.receipt.ID = 7
			tt.receipt.OrderNumber = "ORD-7"
			tt.receipt.Total = 50.5
			got := emailFor(t, tt.receipt)
			for part, body := range map[string]string{"HTML": got.HTML, "Text": got.Text} {
				if !strings.Contains(body, "ORD-7") || !strings.Contains(body, "50.50") {
					t.Errorf("%s lost the order number or total: %s", part, body)
				}
				for _, want := range tt.want {
					if !strings.Contains(body, want) {
						t.Errorf("%s does not say %q: %s", part, want, body)
					}
				}
				for _, never := range tt.never {
					if strings.Contains(body, never) {
						t.Errorf("%s says %q: %s", part, never, body)
					}
				}
			}
		})
	}
}
