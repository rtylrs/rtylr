// Package storecredit keeps the money customers leave with the business:
// deposits taken at the till, and what a tab payment left over once every open
// invoice was paid. The balance is per customer and currency, and every change
// is a ledger row that is reversed, never edited or deleted.
package storecredit

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"net/http"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/pos/storecredit/internal/api"
	"github.com/voxire/onion/internal/modules/pos/storecredit/internal/application"
	"github.com/voxire/onion/internal/modules/pos/storecredit/internal/domain"
	moduleinfra "github.com/voxire/onion/internal/modules/pos/storecredit/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/currency"
	"github.com/voxire/onion/internal/platform/posoperator"
	posstatementv1 "github.com/voxire/voxie/gen/go/pos/customer_statement/v1"
)

type Module struct {
	service    *application.Service
	statements *application.StatementService
	gate       *posoperator.Gate
}

var _ poscontract.StoreCreditDepositor = (*Module)(nil)

func NewModule(db *sql.DB) *Module {
	repo := moduleinfra.NewRepository(db)
	service := application.NewService(repo)
	return &Module{service: service, statements: application.NewStatementService(service, repo)}
}

// RegisterAPI serves the customer statement.
func (m *Module) RegisterAPI(mux *http.ServeMux) {
	if err := posstatementv1.RegisterCustomerStatementServiceServer(
		&api.StatementAPI{Service: m.statements, Gate: m.gate},
		posstatementv1.WithMux(mux),
	); err != nil {
		panic(fmt.Errorf("register POS customer statement service: %w", err))
	}
}

// GetAnonymousRoutes is empty: a statement always needs a signed in till.
func (m *Module) GetAnonymousRoutes() []string {
	return []string{}
}

// WithRegisterGate lets a till read statements under Use the Register,
// checked against the PIN employee when the till sends their token.
func (m *Module) WithRegisterGate(gate *posoperator.Gate) *Module {
	m.gate = gate
	return m
}

// WithStatementSources sets where a statement reads the customer's invoices
// and payments, and their name and phone. Without them every statement fails.
func (m *Module) WithStatementSources(accounts poscontract.CustomerAccountReader, contact func(ctx context.Context, businessID, customerID int64) (name, phone string, err error)) *Module {
	m.statements.SetSources(accounts, contact)
	return m
}

// WithCustomerExistsReader sets how a deposit checks that its customer belongs
// to the business. Without it every deposit is refused.
func (m *Module) WithCustomerExistsReader(read func(ctx context.Context, businessID, customerID int64) (bool, error)) *Module {
	m.service.SetCustomerExistsReader(read)
	return m
}

// DepositStoreCredit adds a deposit to the customer's balance in its currency.
func (m *Module) DepositStoreCredit(ctx context.Context, businessID int64, deposit poscontract.StoreCreditDeposit) (poscontract.StoreCreditReceipt, error) {
	t, _, err := m.service.Deposit(ctx, businessID, application.DepositInput{
		CustomerID: deposit.CustomerID, Currency: deposit.Currency, Amount: deposit.Amount,
		ClientRef: deposit.Reference, RegisterEntryID: deposit.RegisterEntryID,
		LocationID: deposit.LocationID, CreatedBy: deposit.RecordedBy, Note: deposit.Note,
	})
	switch {
	case errors.Is(err, domain.ErrInvalid):
		return poscontract.StoreCreditReceipt{}, poscontract.ErrStoreCreditInvalid
	case errors.Is(err, domain.ErrCustomerNotFound):
		return poscontract.StoreCreditReceipt{}, poscontract.ErrStoreCreditCustomer
	case errors.Is(err, domain.ErrClientRefReused):
		return poscontract.StoreCreditReceipt{}, poscontract.ErrStoreCreditReferenceReused
	case err != nil:
		return poscontract.StoreCreditReceipt{}, err
	}
	minor := 2
	if cur, ok := currency.Lookup(t.Currency); ok {
		minor = cur.MinorUnits
	}
	return poscontract.StoreCreditReceipt{
		TransactionID: t.ID, Currency: t.Currency,
		Amount: t.Amount.Format(minor), Balance: t.BalanceAfter.Format(minor),
	}, nil
}

// RegisterEntryHook is what the Register calls once it records a customer
// entry: a deposit becomes store credit, and a payment pays the customer's
// open invoices through payments, with the rest kept as store credit.
func (m *Module) RegisterEntryHook(payments poscontract.CustomerPaymentApplier) poscontract.RegisterEntryHook {
	return application.NewRegisterEntryHook(m.service, payments)
}
