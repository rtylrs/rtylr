package api

import (
	"testing"

	"github.com/voxire/onion/internal/modules/finance/expenses/internal/domain"
)

func TestExpensePayloadNamesTheTillItCameFrom(t *testing.T) {
	entry, paid := int64(41), 100000.0
	got := newExpensePayload(domain.Expense{
		ID: 1, Amount: 1.12, Currency: "USD", Status: "approved", Reference: "INV-77", SourceType: domain.SourceRegisterEntry, SourceID: &entry,
		ReviewStatus: domain.ReviewPending, OriginalAmount: &paid, OriginalCurrency: "LBP", ExchangeRate: "89500",
	})
	if got.GetReference() != "INV-77" || got.GetSourceType() != "pos_register_entry" || got.GetSourceId() != 41 || got.GetReviewStatus() != "pending" ||
		got.GetOriginalAmount() != 100000 || got.GetOriginalCurrency() != "LBP" || got.GetExchangeRate() != "89500" {
		t.Fatalf("payload %+v", got)
	}

	typed := newExpensePayload(domain.Expense{ID: 2, ReviewStatus: "none"})
	if typed.Reference != nil || typed.SourceType != nil || typed.SourceId != nil || typed.OriginalAmount != nil || typed.OriginalCurrency != nil || typed.ExchangeRate != nil {
		t.Fatalf("an expense typed in Finance names a source: %+v", typed)
	}
}
