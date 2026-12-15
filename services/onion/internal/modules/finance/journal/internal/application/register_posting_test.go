package application

import (
	"context"
	"errors"
	"fmt"
	"testing"

	"github.com/voxire/onion/internal/modules/finance/journal/internal/domain"
	"github.com/voxire/onion/internal/platform/financeaccounts"
	"github.com/voxire/onion/internal/platform/money"
)

type postedLine struct {
	src           domain.OperationalSource
	debit, credit int64
}

type recordingRepo struct {
	mockRepo
	posted []postedLine
}

func (r *recordingRepo) PostOperationalEntry(_ context.Context, src domain.OperationalSource, debit, credit int64) (bool, error) {
	r.posted = append(r.posted, postedLine{src: src, debit: debit, credit: credit})
	return true, nil
}

// fakeAccounts hands out a distinct id for every account a posting asks for,
// and remembers which business and currency asked.
type fakeAccounts struct {
	ids   map[string]int64
	asked []string
}

func (f *fakeAccounts) id(key string) int64 {
	if f.ids == nil {
		f.ids = map[string]int64{}
	}
	if id, ok := f.ids[key]; ok {
		return id
	}
	id := int64(len(f.ids) + 1)
	f.ids[key] = id
	return id
}

func (f *fakeAccounts) EnsureLedgerAccounts(_ context.Context, _, businessID int64, currency string) (financeaccounts.LedgerAccounts, error) {
	f.asked = append(f.asked, fmt.Sprintf("ledger/%d/%s", businessID, currency))
	return financeaccounts.LedgerAccounts{
		Cash:              f.id(fmt.Sprintf("%d/%s/cash", businessID, currency)),
		Bank:              f.id(fmt.Sprintf("%d/%s/bank", businessID, currency)),
		Sales:             f.id(fmt.Sprintf("%d/%s/sales", businessID, currency)),
		OperatingExpenses: f.id(fmt.Sprintf("%d/%s/expenses", businessID, currency)),
	}, nil
}

func (f *fakeAccounts) EnsureRegisterAccount(_ context.Context, _, businessID int64, currency string, account financeaccounts.RegisterAccount) (int64, error) {
	key := fmt.Sprintf("%d/%s/%s/%d", businessID, currency, account.Kind, account.LocationID)
	f.asked = append(f.asked, key)
	return f.id(key), nil
}

func newRegisterService() (*Service, *recordingRepo, *fakeAccounts) {
	repo := &recordingRepo{}
	accounts := &fakeAccounts{}
	s := &Service{repo: repo}
	s.SetLedgerAccountProvider(accounts)
	s.SetRegisterAccountProvider(accounts)
	return s, repo, accounts
}

func posting(entryType, from, to, amount string) domain.RegisterPosting {
	return domain.RegisterPosting{
		EntryID: 501, BusinessID: 101, LocationID: 4, LocationName: "Hamra",
		Type: entryType, From: from, To: to, Amount: amount, Currency: "USD",
		OccurredOn: "2026-12-15", Description: "Change for the morning",
	}
}

func TestPostRegisterEntryDebitsWhereTheCashWentAndCreditsWhereItCameFrom(t *testing.T) {
	cases := []struct {
		name, entryType, from, to string
		debit, credit             string
	}{
		{"drop", "drop", "drawer", "safe", "101/USD/safe/4", "101/USD/drawer/4"},
		{"top-up from the safe", "cash_in", "safe", "drawer", "101/USD/drawer/4", "101/USD/safe/4"},
		{"cash in from outside", "cash_in", "outside", "drawer", "101/USD/drawer/4", "101/USD/cash_in_to_classify/0"},
		{"cash out", "cash_out", "drawer", "outside", "101/USD/expenses", "101/USD/drawer/4"},
		{"swap out", "swap_out", "drawer", "exchange", "101/USD/exchange/0", "101/USD/drawer/4"},
		{"swap in", "swap_in", "exchange", "drawer", "101/USD/drawer/4", "101/USD/exchange/0"},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			s, repo, accounts := newRegisterService()
			if err := s.PostRegisterEntry(context.Background(), posting(tc.entryType, tc.from, tc.to, "12.500")); err != nil {
				t.Fatalf("post: %v", err)
			}
			if len(repo.posted) != 1 {
				t.Fatalf("posted %d entries, want 1", len(repo.posted))
			}
			got := repo.posted[0]
			if got.debit != accounts.ids[tc.debit] || got.credit != accounts.ids[tc.credit] {
				t.Fatalf("debit %d credit %d, want %s (%d) and %s (%d)", got.debit, got.credit, tc.debit, accounts.ids[tc.debit], tc.credit, accounts.ids[tc.credit])
			}
			if got.debit == got.credit {
				t.Fatal("debit and credit are the same account")
			}
			if got.src.Amount != money.Amount(1250) {
				t.Fatalf("amount %d cents, want 1250", got.src.Amount)
			}
			if got.src.Kind != domain.SourceRegisterEntry || got.src.ID != 501 || got.src.BusinessID != 101 || got.src.OwnerID != 101 {
				t.Fatalf("source %+v does not name entry 501 of business 101", got.src)
			}
			if got.src.Date != "2026-12-15" || got.src.Currency != "USD" {
				t.Fatalf("source %+v lost its date or currency", got.src)
			}
		})
	}
}

func TestPostRegisterEntryUsesEachLocationsOwnDrawer(t *testing.T) {
	s, repo, accounts := newRegisterService()
	first := posting("drop", "drawer", "safe", "5.000")
	second := first
	second.EntryID, second.LocationID = 502, 9
	for _, p := range []domain.RegisterPosting{first, second} {
		if err := s.PostRegisterEntry(context.Background(), p); err != nil {
			t.Fatal(err)
		}
	}
	if repo.posted[0].credit == repo.posted[1].credit {
		t.Fatalf("two locations credited the same drawer account %d", repo.posted[0].credit)
	}
	if accounts.ids["101/USD/drawer/9"] != repo.posted[1].credit {
		t.Fatal("location 9's drop did not credit location 9's drawer")
	}
}

func TestPostRegisterEntryKeepsEachCurrencyAndBusinessInItsOwnAccounts(t *testing.T) {
	s, repo, _ := newRegisterService()
	usd := posting("drop", "drawer", "safe", "5.000")
	lbp := usd
	lbp.EntryID, lbp.Currency, lbp.Amount = 502, "LBP", "450000.000"
	other := usd
	other.EntryID, other.BusinessID = 503, 202
	for _, p := range []domain.RegisterPosting{usd, lbp, other} {
		if err := s.PostRegisterEntry(context.Background(), p); err != nil {
			t.Fatal(err)
		}
	}
	seen := map[int64]bool{}
	for _, line := range repo.posted {
		if seen[line.debit] || seen[line.credit] {
			t.Fatalf("an account was shared across currencies or businesses: %+v", repo.posted)
		}
		seen[line.debit], seen[line.credit] = true, true
	}
	if repo.posted[2].src.BusinessID != 202 || repo.posted[2].src.OwnerID != 202 {
		t.Fatalf("business 202's entry posted as %+v", repo.posted[2].src)
	}
}

func TestPostRegisterEntryNeverRoundsAThirdDecimalIntoTheJournal(t *testing.T) {
	s, repo, _ := newRegisterService()
	p := posting("drop", "drawer", "safe", "1.235")
	p.Currency = "KWD"
	if err := s.PostRegisterEntry(context.Background(), p); err != nil {
		t.Fatalf("a held entry must not fail its fact: %v", err)
	}
	if len(repo.posted) != 0 {
		t.Fatalf("posted %+v, want nothing", repo.posted)
	}
}

func TestPostRegisterEntryPostsAThreePlaceAmountWhoseThirdPlaceIsZero(t *testing.T) {
	s, repo, _ := newRegisterService()
	p := posting("drop", "drawer", "safe", "1.230")
	p.Currency = "KWD"
	if err := s.PostRegisterEntry(context.Background(), p); err != nil {
		t.Fatal(err)
	}
	if len(repo.posted) != 1 || repo.posted[0].src.Amount != money.Amount(123) {
		t.Fatalf("posted %+v, want 1.23", repo.posted)
	}
}

func TestPostRegisterEntryRefusesWhenNotWiredSoTheFactIsKept(t *testing.T) {
	s := &Service{repo: &recordingRepo{}}
	err := s.PostRegisterEntry(context.Background(), posting("drop", "drawer", "safe", "5.000"))
	if !errors.Is(err, ErrRegisterPostingNotWired) {
		t.Fatalf("got %v, want ErrRegisterPostingNotWired", err)
	}
}

func TestPostRegisterEntryRefusesAnUnknownPlaceOrABadAmount(t *testing.T) {
	for _, p := range []domain.RegisterPosting{
		posting("drop", "drawer", "bank", "5.000"),
		posting("drop", "drawer", "safe", "-5.000"),
		posting("drop", "drawer", "safe", "five"),
		// Malformed amounts are errors, never mistaken for a held third decimal.
		posting("drop", "drawer", "safe", "1.23.4"),
		posting("drop", "drawer", "safe", "1.230abc"),
		posting("drop", "drawer", "safe", "1.23x"),
		posting("drop", "drawer", "safe", "1.2345"),
		posting("drop", "drawer", "safe", "0.000"),
	} {
		s, repo, _ := newRegisterService()
		if err := s.PostRegisterEntry(context.Background(), p); err == nil {
			t.Fatalf("posting %+v was accepted", p)
		}
		if len(repo.posted) != 0 {
			t.Fatalf("posting %+v wrote %+v", p, repo.posted)
		}
	}
}

func TestRegisterDescriptionNamesTheMoveAndTheLocation(t *testing.T) {
	got := registerDescription(posting("cash_in", "safe", "drawer", "5.000"))
	want := "Register top-up from the safe at Hamra: Change for the morning"
	if got != want {
		t.Fatalf("got %q, want %q", got, want)
	}
}
