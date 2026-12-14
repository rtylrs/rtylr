// Package storecredit keeps the money customers leave with the business:
// deposits taken at the till, and what a tab payment left over once every open
// invoice was paid. The balance is per customer and currency, and every change
// is a ledger row that is reversed, never edited or deleted.
package storecredit

import (
	"context"
	"database/sql"
	"errors"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/pos/storecredit/internal/application"
	"github.com/voxire/onion/internal/modules/pos/storecredit/internal/domain"
	moduleinfra "github.com/voxire/onion/internal/modules/pos/storecredit/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/currency"
)

type Module struct {
	service *application.Service
}

var _ poscontract.StoreCreditDepositor = (*Module)(nil)

func NewModule(db *sql.DB) *Module {
	return &Module{service: application.NewService(moduleinfra.NewRepository(db))}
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
