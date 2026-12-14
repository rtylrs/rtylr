package application

import (
	"context"
	"strings"

	"github.com/voxire/onion/internal/modules/pos/storecredit/internal/domain"
)

const (
	maxClientRef    = 64
	maxNote         = 500
	defaultPageSize = 50
	maxPageSize     = 100
)

type repository interface {
	Record(ctx context.Context, businessID int64, c domain.Change) (domain.Transaction, bool, error)
	Transaction(ctx context.Context, businessID, id int64) (domain.Transaction, error)
	TransactionByClientRef(ctx context.Context, businessID int64, clientRef string) (domain.Transaction, bool, error)
	Balances(ctx context.Context, businessID, customerID int64) ([]domain.Balance, error)
	Transactions(ctx context.Context, businessID, customerID int64, limit, offset int32) ([]domain.Transaction, error)
}

// CustomerExistsReader answers whether a customer belongs to the business.
type CustomerExistsReader func(ctx context.Context, businessID, customerID int64) (bool, error)

type Service struct {
	repo      repository
	customers CustomerExistsReader
}

func NewService(repo repository) *Service {
	return &Service{repo: repo}
}

func (s *Service) SetCustomerExistsReader(read CustomerExistsReader) {
	s.customers = read
}

// DepositInput is money a customer leaves with the business.
type DepositInput struct {
	CustomerID      int64
	Currency        string
	Amount          string
	ClientRef       string
	RegisterEntryID int64
	LocationID      int64
	CreatedBy       int64
	Note            string
}

// Deposit adds to the customer's balance in the deposit's currency. The same
// client_ref returns the first deposit.
func (s *Service) Deposit(ctx context.Context, businessID int64, in DepositInput) (domain.Transaction, bool, error) {
	code, amount, err := domain.AmountFor(in.Currency, in.Amount)
	if err != nil || in.CustomerID <= 0 || !validRef(in.ClientRef) || len(in.Note) > maxNote {
		return domain.Transaction{}, false, domain.ErrInvalid
	}
	if err := s.requireCustomer(ctx, businessID, in.CustomerID); err != nil {
		return domain.Transaction{}, false, err
	}
	return s.repo.Record(ctx, businessID, domain.Change{
		CustomerID: in.CustomerID, Type: domain.TypeDeposit, Currency: code, Amount: amount,
		ClientRef: strings.TrimSpace(in.ClientRef), RegisterEntryID: in.RegisterEntryID,
		LocationID: in.LocationID, CreatedBy: in.CreatedBy, Note: strings.TrimSpace(in.Note),
	})
}

// RedeemInput is store credit spent on an order.
type RedeemInput struct {
	CustomerID int64
	Currency   string
	Amount     string
	OrderID    int64
	ClientRef  string
	LocationID int64
	CreatedBy  int64
}

// Redeem spends the customer's credit on an order. It is refused when the
// balance is short; nothing is spent in part.
func (s *Service) Redeem(ctx context.Context, businessID int64, in RedeemInput) (domain.Transaction, bool, error) {
	code, amount, err := domain.AmountFor(in.Currency, in.Amount)
	if err != nil || in.CustomerID <= 0 || in.OrderID <= 0 || !validRef(in.ClientRef) {
		return domain.Transaction{}, false, domain.ErrInvalid
	}
	return s.repo.Record(ctx, businessID, domain.Change{
		CustomerID: in.CustomerID, Type: domain.TypeRedeem, Currency: code, Amount: -amount,
		OrderID: in.OrderID, ClientRef: strings.TrimSpace(in.ClientRef),
		LocationID: in.LocationID, CreatedBy: in.CreatedBy,
	})
}

// ReverseInput undoes one transaction.
type ReverseInput struct {
	TransactionID int64
	ClientRef     string
	CreatedBy     int64
	Note          string
}

// Reverse writes the exact opposite of a transaction. A deposit already spent
// cannot be reversed, since the balance would go below zero.
func (s *Service) Reverse(ctx context.Context, businessID int64, in ReverseInput) (domain.Transaction, bool, error) {
	if in.TransactionID <= 0 || !validRef(in.ClientRef) || len(in.Note) > maxNote {
		return domain.Transaction{}, false, domain.ErrInvalid
	}
	original, err := s.repo.Transaction(ctx, businessID, in.TransactionID)
	if err != nil {
		return domain.Transaction{}, false, err
	}
	if original.Type == domain.TypeReversal {
		return domain.Transaction{}, false, domain.ErrNotReversible
	}
	return s.repo.Record(ctx, businessID, domain.Change{
		CustomerID: original.CustomerID, Type: domain.TypeReversal, Currency: original.Currency,
		Amount: -original.Amount, OrderID: original.OrderID, ReversesID: original.ID,
		ClientRef: strings.TrimSpace(in.ClientRef), LocationID: original.LocationID,
		CreatedBy: in.CreatedBy, Note: strings.TrimSpace(in.Note),
	})
}

// Balances lists what a customer holds, one line per currency.
func (s *Service) Balances(ctx context.Context, businessID, customerID int64) ([]domain.Balance, error) {
	if customerID <= 0 {
		return nil, domain.ErrInvalid
	}
	return s.repo.Balances(ctx, businessID, customerID)
}

// Transactions returns a page of a customer's changes, newest first, and
// whether more follow.
func (s *Service) Transactions(ctx context.Context, businessID, customerID int64, page, pageSize int32) ([]domain.Transaction, bool, error) {
	if customerID <= 0 {
		return nil, false, domain.ErrInvalid
	}
	if pageSize <= 0 || pageSize > maxPageSize {
		pageSize = defaultPageSize
	}
	if page < 1 {
		page = 1
	}
	if maxPage := int32(1 << 30 / int(pageSize)); page > maxPage {
		page = maxPage
	}
	rows, err := s.repo.Transactions(ctx, businessID, customerID, pageSize+1, (page-1)*pageSize)
	if err != nil {
		return nil, false, err
	}
	more := len(rows) > int(pageSize)
	if more {
		rows = rows[:pageSize]
	}
	return rows, more, nil
}

func (s *Service) requireCustomer(ctx context.Context, businessID, customerID int64) error {
	if s.customers == nil {
		return domain.ErrCustomerNotFound
	}
	ok, err := s.customers(ctx, businessID, customerID)
	if err != nil {
		return err
	}
	if !ok {
		return domain.ErrCustomerNotFound
	}
	return nil
}

func validRef(ref string) bool {
	ref = strings.TrimSpace(ref)
	return ref != "" && len(ref) <= maxClientRef
}
