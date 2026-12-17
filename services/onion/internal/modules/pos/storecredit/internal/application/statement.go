package application

import (
	"context"
	"errors"
	"fmt"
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

// openEnd is the last day of a period with no end, so everything recorded up
// to now is in it whatever the business's timezone, and so is an invoice dated
// later, which the till already collects. No period runs past it: the database
// holds no date after the year 9999.
var openEnd = time.Date(9000, 1, 1, 0, 0, 0, 0, time.UTC)

type statementRepository interface {
	StatementCredit(ctx context.Context, businessID, customerID int64, from, end time.Time, limit int) ([]domain.StatementOpening, []domain.CreditChange, error)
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
// included. A zero to means up to now.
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

	openings, changes, err := s.repo.StatementCredit(ctx, businessID, customerID, from, to.AddDate(0, 0, 1), maxStatementLines)
	if err != nil {
		return CustomerStatement{}, err
	}
	account, err := s.accounts.CustomerAccount(ctx, businessID, customerID, poscontract.CustomerAccountPeriod{From: from, To: to, Limit: maxStatementLines})
	if errors.Is(err, poscontract.ErrCustomerAccountTooLong) {
		return CustomerStatement{}, domain.ErrStatementTooLong
	}
	if err != nil {
		return CustomerStatement{}, fmt.Errorf("read customer account: %w", err)
	}

	due := map[string]currency.Amount{}
	for _, t := range account.Totals {
		amounts, err := parseAmounts(t.ChargedBefore, t.PaidBefore, t.DueNow)
		if err != nil {
			return CustomerStatement{}, err
		}
		openings = append(openings, domain.StatementOpening{Currency: t.Currency, Owed: amounts[0] - amounts[1]})
		due[currency.Normalize(t.Currency)] += amounts[2]
	}
	entries, err := s.entries(ctx, businessID, account, changes)
	if err != nil {
		return CustomerStatement{}, err
	}
	statements := domain.BuildStatements(openings, entries)
	if upToNow {
		s.checkAgainstBalances(ctx, businessID, customerID, statements, due)
	}
	return CustomerStatement{Name: name, Phone: phone, Statements: statements}, nil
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

// checkAgainstBalances compares a statement that runs to now with the
// balances Finance and the store credit ledger keep. They are separate sums
// of the same records, so a difference means one of them is wrong; the
// statement still shows what its lines say.
func (s *StatementService) checkAgainstBalances(ctx context.Context, businessID, customerID int64, statements []domain.Statement, due map[string]currency.Amount) {
	held := map[string]currency.Amount{}
	balances, err := s.repo.Balances(ctx, businessID, customerID)
	if err != nil {
		logger.Ctx(ctx).Warn("customer statement could not read the store credit balances", logger.Any("business_id", businessID), logger.Error(err))
		return
	}
	for _, b := range balances {
		held[currency.Normalize(b.Currency)] += b.Amount
	}
	for _, st := range statements {
		if st.Owed != due[st.Currency] || st.Credit != held[st.Currency] {
			logger.Ctx(ctx).Error("customer statement does not match the balances",
				logger.Any("business_id", businessID), logger.Any("customer_id", customerID), logger.Any("currency", st.Currency),
				logger.Any("statement_owed", st.Owed.String()), logger.Any("invoices_due", due[st.Currency].String()),
				logger.Any("statement_credit", st.Credit.String()), logger.Any("credit_balance", held[st.Currency].String()))
		}
	}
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
