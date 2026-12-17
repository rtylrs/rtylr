package application

import (
	"context"
	"errors"
	"fmt"
	"sort"
	"strings"
	"time"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/pos/storecredit/internal/domain"
	"github.com/voxire/onion/internal/platform/currency"
	"github.com/voxire/onion/internal/platform/logger"
)

// maxStatementLines is the most charges, payments or credit changes one
// statement reads. A longer period is refused: a statement cut short would
// not add up.
const maxStatementLines = 500

// statementAttempts is how often a statement is read before one that does not
// match the balances is refused.
const statementAttempts = 2

// openEnd is the last day of a period with no end, so everything recorded up
// to now is in it whatever the business's timezone, and so is an invoice dated
// later, which the till already collects. No period runs past it: the database
// holds no date after the year 9999.
var openEnd = time.Date(9000, 1, 1, 0, 0, 0, 0, time.UTC)

type statementRepository interface {
	StatementCredit(ctx context.Context, businessID, customerID int64, from, end time.Time, limit int) ([]domain.CreditSum, []domain.CreditChange, error)
	OrderNumbers(ctx context.Context, businessID int64, orderIDs []int64) (map[int64]string, error)
	Balances(ctx context.Context, businessID, customerID int64) ([]domain.Balance, error)
}

// CustomerContactReader reads the name and phone of one of the business's
// customers.
type CustomerContactReader func(ctx context.Context, businessID, customerID int64) (name, phone string, err error)

// StatementService puts a customer's Finance invoices and payments and their
// store credit on one statement.
type StatementService struct {
	credit   *Service
	repo     statementRepository
	accounts poscontract.CustomerAccountReader
	contacts CustomerContactReader
}

func NewStatementService(credit *Service, repo statementRepository) *StatementService {
	return &StatementService{credit: credit, repo: repo}
}

// SetSources wires Finance's side of the account and the customer's contact.
func (s *StatementService) SetSources(accounts poscontract.CustomerAccountReader, contacts CustomerContactReader) {
	s.accounts, s.contacts = accounts, contacts
}

// CustomerStatement is who a statement is for and what it says.
type CustomerStatement struct {
	Name       string
	Phone      string
	Statements []domain.Statement
}

// Statement reads the customer's account from one day to another, both
// included. A zero to means up to now. One that does not match the balances
// Finance and the store credit ledger keep is refused, never returned.
func (s *StatementService) Statement(ctx context.Context, businessID, customerID int64, from, to time.Time) (CustomerStatement, error) {
	upToNow := to.IsZero()
	if upToNow {
		to = openEnd
	}
	if customerID <= 0 || from.IsZero() || to.Before(from) || to.After(openEnd) {
		return CustomerStatement{}, domain.ErrInvalid
	}
	if s.accounts == nil || s.contacts == nil {
		return CustomerStatement{}, errors.New("customer statements are not wired")
	}
	if err := s.credit.requireCustomer(ctx, businessID, customerID); err != nil {
		return CustomerStatement{}, err
	}
	name, phone, err := s.contacts(ctx, businessID, customerID)
	if err != nil {
		return CustomerStatement{}, fmt.Errorf("read customer contact: %w", err)
	}

	// The account is read in parts, and a payment can land between them: a
	// statement that does not match the balances is read once more.
	for attempt := 1; ; attempt++ {
		statements, differences, err := s.readStatements(ctx, businessID, customerID, from, to, upToNow)
		if err != nil {
			return CustomerStatement{}, err
		}
		if len(differences) == 0 {
			return CustomerStatement{Name: name, Phone: phone, Statements: statements}, nil
		}
		if attempt == statementAttempts {
			logger.Ctx(ctx).Error("customer statement does not match the balances",
				logger.Any("business_id", businessID), logger.Any("customer_id", customerID), logger.Any("differences", differences))
			return CustomerStatement{}, domain.ErrStatementMismatch
		}
	}
}

// readStatements reads the whole account once and says where it does not
// match the balances Finance and the store credit ledger keep.
func (s *StatementService) readStatements(ctx context.Context, businessID, customerID int64, from, to time.Time, upToNow bool) ([]domain.Statement, []string, error) {
	credit, changes, err := s.repo.StatementCredit(ctx, businessID, customerID, from, to.AddDate(0, 0, 1), maxStatementLines)
	if err != nil {
		return nil, nil, err
	}
	account, err := s.accounts.CustomerAccount(ctx, businessID, customerID, poscontract.CustomerAccountPeriod{From: from, To: to, Limit: maxStatementLines})
	if errors.Is(err, poscontract.ErrCustomerAccountTooLong) {
		return nil, nil, domain.ErrStatementTooLong
	}
	if err != nil {
		return nil, nil, fmt.Errorf("read customer account: %w", err)
	}
	// Read last, so store credit a payment left after the first read shows up
	// as a difference.
	balances, err := s.repo.Balances(ctx, businessID, customerID)
	if err != nil {
		return nil, nil, fmt.Errorf("read store credit balances: %w", err)
	}

	openings := make([]domain.StatementOpening, 0, len(credit)+len(account.Totals))
	recorded, kept := map[string]position{}, map[string]position{}
	for _, c := range credit {
		openings = append(openings, domain.StatementOpening{Currency: c.Currency, Credit: c.Before})
		add(recorded, c.Currency, position{credit: c.Total})
	}
	for _, t := range account.Totals {
		amounts, err := parseAmounts(t.ChargedBefore, t.PaidBefore, t.Charged, t.Paid, t.DueNow)
		if err != nil {
			return nil, nil, err
		}
		openings = append(openings, domain.StatementOpening{Currency: t.Currency, Owed: amounts[0] - amounts[1]})
		add(recorded, t.Currency, position{owed: amounts[2] - amounts[3]})
		add(kept, t.Currency, position{owed: amounts[4]})
	}
	for _, b := range balances {
		add(kept, b.Currency, position{credit: b.Amount})
	}

	entries, err := s.entries(ctx, businessID, account, changes)
	if err != nil {
		return nil, nil, err
	}
	statements := domain.BuildStatements(openings, entries)
	differences := differ("records", recorded, kept)
	if upToNow {
		shown := map[string]position{}
		for _, st := range statements {
			add(shown, st.Currency, position{owed: st.Owed, credit: st.Credit})
		}
		differences = append(differences, differ("statement", shown, kept)...)
	}
	return statements, differences, nil
}

// position is what a customer owes and holds in one currency.
type position struct{ owed, credit currency.Amount }

func add(positions map[string]position, code string, p position) {
	code = currency.Normalize(code)
	sum := positions[code]
	positions[code] = position{owed: sum.owed + p.owed, credit: sum.credit + p.credit}
}

// differ lists every currency in which what was read is not what the books
// keep, including one that only either side has.
func differ(what string, read, kept map[string]position) []string {
	codes := map[string]bool{}
	for code := range read {
		codes[code] = true
	}
	for code := range kept {
		codes[code] = true
	}
	var out []string
	for code := range codes {
		if r, k := read[code], kept[code]; r != k {
			out = append(out, fmt.Sprintf("%s %s: owed %s and credit %s, kept as %s and %s", what, code, r.owed, r.credit, k.owed, k.credit))
		}
	}
	sort.Strings(out)
	return out
}

func (s *StatementService) entries(ctx context.Context, businessID int64, account poscontract.CustomerAccount, changes []domain.CreditChange) ([]domain.StatementEntry, error) {
	orderIDs := make([]int64, 0, len(account.Charges))
	for _, c := range account.Charges {
		if c.OrderID > 0 {
			orderIDs = append(orderIDs, c.OrderID)
		}
	}
	for _, c := range changes {
		if c.OrderID > 0 {
			orderIDs = append(orderIDs, c.OrderID)
		}
	}
	numbers, err := s.repo.OrderNumbers(ctx, businessID, orderIDs)
	if err != nil {
		return nil, err
	}

	entries := make([]domain.StatementEntry, 0, len(account.Charges)+len(account.Payments)+len(changes))
	for _, c := range account.Charges {
		amount, err := currency.ParseAmount(c.Amount)
		if err != nil {
			return nil, err
		}
		e := domain.StatementEntry{Date: day(c.Date), At: c.RecordedAt, Kind: domain.LineInvoice, Number: c.InvoiceNumber, Cancelled: c.Cancelled, Currency: c.Currency, Owed: amount}
		if number := numbers[c.OrderID]; number != "" {
			e.Kind, e.Number = domain.LineOrder, number
		}
		entries = append(entries, e)
	}
	for _, p := range account.Payments {
		amount, err := currency.ParseAmount(p.Amount)
		if err != nil {
			return nil, err
		}
		e := domain.StatementEntry{Date: day(p.Date), At: p.RecordedAt, Kind: domain.LinePayment, Number: p.InvoiceNumber, Method: p.Method, Currency: p.Currency, Owed: -amount}
		if strings.HasPrefix(p.Reference, poscontract.CustomerPaymentReferencePrefix) {
			e.Group, e.Number = p.Reference, ""
		}
		entries = append(entries, e)
	}
	for _, c := range changes {
		e := domain.StatementEntry{Date: day(c.HappenedAt), At: c.RecordedAt, Method: c.Method, Currency: c.Currency, Credit: c.Amount, Number: numbers[c.OrderID]}
		switch {
		case c.EntryType == poscontract.RegisterEntryCustomerPayment && c.Type == domain.TypeDeposit:
			// What a tab payment left over: the same line as what it paid.
			e.Kind, e.Group = domain.LinePayment, c.ClientRef
		case c.Type == domain.TypeDeposit:
			e.Kind = domain.LineDeposit
		case c.Type == domain.TypeRedeem:
			e.Kind = domain.LineCreditUsed
		case c.Type == domain.TypeReversal:
			e.Kind = domain.LineReversal
		default:
			e.Kind = domain.LineCreditChange
		}
		entries = append(entries, e)
	}
	return entries, nil
}

func parseAmounts(values ...string) ([]currency.Amount, error) {
	out := make([]currency.Amount, len(values))
	for i, v := range values {
		amount, err := currency.ParseAmount(v)
		if err != nil {
			return nil, err
		}
		out[i] = amount
	}
	return out, nil
}

func day(t time.Time) time.Time {
	y, m, d := t.UTC().Date()
	return time.Date(y, m, d, 0, 0, 0, 0, time.UTC)
}
