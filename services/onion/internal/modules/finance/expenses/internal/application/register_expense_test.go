package application

import (
	"context"
	"strings"
	"testing"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/finance/expenses/internal/domain"
)

func tillEntry() poscontract.RecordedRegisterEntry {
	return poscontract.RecordedRegisterEntry{
		Type: poscontract.RegisterEntryExpense, Amount: "5.000", Currency: "USD", BaseAmount: "5.000", BaseCurrency: "USD", ExchangeRate: "1",
		OccurredOn: "2026-12-15", LocationName: "Hamra",
	}
}

func TestRecordRegisterExpenseRefusesWhatIsNotAnExpense(t *testing.T) {
	for name, change := range map[string]func(*poscontract.RecordedRegisterEntry){
		"a cash out":        func(e *poscontract.RecordedRegisterEntry) { e.Type = poscontract.RegisterEntryCashOut },
		"no amount":         func(e *poscontract.RecordedRegisterEntry) { e.Amount = "0.000" },
		"a negative amount": func(e *poscontract.RecordedRegisterEntry) { e.Amount = "-5.000" },
		"a broken amount":   func(e *poscontract.RecordedRegisterEntry) { e.Amount = "five" },
		"a broken date":     func(e *poscontract.RecordedRegisterEntry) { e.OccurredOn = "15/12/2026" },
		"a broken base":     func(e *poscontract.RecordedRegisterEntry) { e.Currency, e.BaseAmount = "LBP", "x" },
		"a negative base":   func(e *poscontract.RecordedRegisterEntry) { e.Currency, e.BaseAmount = "LBP", "-1.000" },
	} {
		repo := &mockRepo{}
		entry := tillEntry()
		change(&entry)
		if err := NewService(context.Background(), repo).RecordRegisterExpense(context.Background(), 7, 8, entry); err == nil {
			t.Errorf("%s was recorded", name)
		}
		if repo.registerExpense.EntryID != 0 {
			t.Errorf("%s reached the repository", name)
		}
	}
}

// A note longer than the column is cut, in characters rather than bytes: the
// database would refuse the expense on every delivery.
func TestRecordRegisterExpenseFitsItsColumns(t *testing.T) {
	repo := &mockRepo{}
	entry := tillEntry()
	entry.Description, entry.ReceiptName = strings.Repeat("م", 700), strings.Repeat("ب", 300)
	entry.ReferenceNumber = strings.Repeat("9", 150)
	if err := NewService(context.Background(), repo).RecordRegisterExpense(context.Background(), 7, 8, entry); err != nil {
		t.Fatal(err)
	}
	got := repo.registerExpense
	if n := len([]rune(got.Description)); n != 500 {
		t.Errorf("description has %d characters, want 500", n)
	}
	if n := len([]rune(got.Vendor)); n != 255 {
		t.Errorf("vendor has %d characters, want 255", n)
	}
	if len(got.Reference) != 100 {
		t.Errorf("reference has %d characters, want 100", len(got.Reference))
	}
}

func TestRecordRegisterExpenseFillsThePhotoOnlyOnARepeat(t *testing.T) {
	entry := tillEntry()
	entry.ReceiptURL = "https://cdn.example.test/r.jpg"
	for _, tc := range []struct {
		err  error
		want string
	}{{nil, ""}, {domain.ErrSourceExists, entry.ReceiptURL}} {
		repo := &mockRepo{registerErr: tc.err}
		if err := NewService(context.Background(), repo).RecordRegisterExpense(context.Background(), 7, 8, entry); err != nil {
			t.Fatal(err)
		}
		if repo.filledReceipt != tc.want {
			t.Errorf("create error %v: filled %q, want %q", tc.err, repo.filledReceipt, tc.want)
		}
	}
}
