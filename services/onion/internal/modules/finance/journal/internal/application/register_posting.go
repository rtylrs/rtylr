package application

import (
	"context"
	"errors"
	"fmt"
	"strings"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/finance/journal/internal/domain"
	"github.com/voxire/onion/internal/platform/financeaccounts"
)

// ErrRegisterPostingNotWired means the journal was started without the
// accounts a Register posting needs. The fact is kept and delivered again.
var ErrRegisterPostingNotWired = errors.New("register postings are not wired to the chart of accounts")

// SetRegisterAccountProvider supplies the drawer, safe and clearing accounts
// Register entries post to.
func (s *Service) SetRegisterAccountProvider(provider financeaccounts.RegisterAccountProvider) {
	s.registerAccounts = provider
}

// PostRegisterEntry posts the cash a Register entry moved as one balanced
// entry: the place the cash went to is debited and the place it came from is
// credited.
//
//	drop:                  Dr Safe                 Cr Drawer
//	top-up from the safe:  Dr Drawer               Cr Safe
//	cash in from outside:  Dr Drawer               Cr Cash in, to classify
//	cash out:              Dr Operating expenses   Cr Drawer
//	swap out:              Dr Exchange clearing    Cr Drawer
//	swap in:               Dr Drawer               Cr Exchange clearing
//
// Money from a customer is not posted here. Finance records the invoice
// payments it makes and posts those, so posting the Register entry too would
// count the same cash twice, and what is left over is money the business
// owes the customer, not money to classify.
//
// Each currency has its own accounts, so nothing is converted. An entry posts
// at most once: a second delivery finds the entry already in the journal.
func (s *Service) PostRegisterEntry(ctx context.Context, posting domain.RegisterPosting) error {
	if s.ledgerAccounts == nil || s.registerAccounts == nil {
		return ErrRegisterPostingNotWired
	}
	if posting.BusinessID <= 0 || posting.EntryID <= 0 {
		return fmt.Errorf("register entry %d of business %d cannot be posted", posting.EntryID, posting.BusinessID)
	}
	if moneyFromCustomer(posting) {
		return nil
	}
	amount, err := registerAmount(posting.Amount)
	if err != nil {
		return fmt.Errorf("register entry %d: %w", posting.EntryID, err)
	}
	debit, err := s.registerPlaceAccount(ctx, posting, posting.To, true)
	if err != nil {
		return err
	}
	credit, err := s.registerPlaceAccount(ctx, posting, posting.From, false)
	if err != nil {
		return err
	}
	posted, err := s.repo.PostOperationalEntry(ctx, domain.OperationalSource{
		Kind: domain.SourceRegisterEntry,
		ID:   posting.EntryID,
		// Accounts and entries follow the module convention of owner_id = business id.
		OwnerID:     posting.BusinessID,
		BusinessID:  posting.BusinessID,
		Date:        posting.OccurredOn,
		Description: registerDescription(posting),
		Amount:      amount,
		Currency:    posting.Currency,
	}, debit, credit)
	if err != nil {
		return err
	}
	if posted {
		invalidateJournalScope(ctx, posting.BusinessID)
	}
	return nil
}

// moneyFromCustomer reports an entry the journal leaves to the invoice payment
// Finance makes from it.
func moneyFromCustomer(posting domain.RegisterPosting) bool {
	return posting.Type == poscontract.RegisterEntryCustomerPayment || posting.Type == poscontract.RegisterEntryCustomerDeposit
}

// registerPlaceAccount is the account of one side of a Register entry. The
// outside of the business is an expense when cash leaves to it, and cash in
// to classify when cash comes from it.
func (s *Service) registerPlaceAccount(ctx context.Context, posting domain.RegisterPosting, place string, debit bool) (int64, error) {
	ensure := func(kind string, locationID int64) (int64, error) {
		return s.registerAccounts.EnsureRegisterAccount(ctx, posting.BusinessID, posting.BusinessID, posting.Currency, financeaccounts.RegisterAccount{
			Kind: kind, LocationID: locationID, LocationName: posting.LocationName,
		})
	}
	switch place {
	case domain.RegisterPlaceDrawer:
		return ensure(financeaccounts.RegisterAccountDrawer, posting.LocationID)
	case domain.RegisterPlaceSafe:
		return ensure(financeaccounts.RegisterAccountSafe, posting.LocationID)
	case domain.RegisterPlaceExchange:
		return ensure(financeaccounts.RegisterAccountExchange, 0)
	case domain.RegisterPlaceOutside:
		if !debit {
			return ensure(financeaccounts.RegisterAccountCashInToClassify, 0)
		}
		accounts, err := s.ledgerAccounts.EnsureLedgerAccounts(ctx, posting.BusinessID, posting.BusinessID, posting.Currency)
		if err != nil {
			return 0, err
		}
		return accounts.OperatingExpenses, nil
	default:
		return 0, fmt.Errorf("register entry %d names an unknown place %q", posting.EntryID, place)
	}
}

// registerAmount reads the till's decimal string, exact to three places.
// Anything that is not such an amount, or is not positive, is an error.
func registerAmount(value string) (domain.Thousandths, error) {
	amount, err := domain.ParseThousandths(value)
	if err != nil {
		return 0, err
	}
	if amount <= 0 {
		return 0, fmt.Errorf("amount %q is not positive", value)
	}
	return amount, nil
}

func registerDescription(posting domain.RegisterPosting) string {
	label := map[string]string{
		"drop":     "drop to the safe",
		"cash_out": "cash out",
		"expense":  "expense",
		"swap_out": "currency swap, out",
		"swap_in":  "currency swap, in",
	}[posting.Type]
	if posting.Type == "cash_in" {
		label = "cash in"
		if posting.From == domain.RegisterPlaceSafe {
			label = "top-up from the safe"
		}
	}
	if label == "" {
		label = posting.Type
	}
	text := "Register " + label
	if location := strings.TrimSpace(posting.LocationName); location != "" {
		text += " at " + location
	}
	if note := strings.TrimSpace(posting.Description); note != "" {
		text += ": " + note
	}
	return text
}
