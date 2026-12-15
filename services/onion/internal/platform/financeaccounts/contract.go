// Package financeaccounts defines the finance account configuration boundary.
package financeaccounts

import (
	"context"
	"errors"
)

var ErrPayrollAccountsNotConfigured = errors.New("payroll accounts are not configured")

// PayrollAccountMapping identifies the tenant-selected chart-of-accounts
// entries used by payroll posting. Zero deductions means deductions are not
// configured because the payroll run had no deductions.
type PayrollAccountMapping struct {
	BusinessID                 int64
	ExpenseAccountID           int64
	PayableAccountID           int64
	DeductionsPayableAccountID int64
}

// PayrollAccountProvider is implemented by the accounts module and consumed
// by journal. Account selection remains tenant configuration, not a journal
// business rule.
type PayrollAccountProvider interface {
	GetPayrollAccountMapping(ctx context.Context, businessID int64) (PayrollAccountMapping, error)
}

// LedgerAccounts are the chart-of-accounts entries that operational postings
// use: money paid from cash or from the bank, revenue from paid invoices, and
// operating expenses.
type LedgerAccounts struct {
	Cash              int64
	Bank              int64
	Sales             int64
	OperatingExpenses int64
}

// LedgerAccountProvider finds the standard accounts operational postings use,
// creating any the business does not have yet. It is implemented by the
// accounts module and consumed by journal.
type LedgerAccountProvider interface {
	EnsureLedgerAccounts(ctx context.Context, ownerID, businessID int64, currency string) (LedgerAccounts, error)
}

// RegisterAccount names an account Register postings use. A drawer or a safe
// has one account per location (LocationID set); the others have one per
// business and currency.
type RegisterAccount struct {
	Kind         string
	LocationID   int64
	LocationName string
}

// Register account kinds.
const (
	// RegisterAccountDrawer is the cash in a location's tills.
	RegisterAccountDrawer = "drawer"
	// RegisterAccountSafe is the cash in a location's safe.
	RegisterAccountSafe = "safe"
	// RegisterAccountExchange clears a currency swap: the currency a swap
	// gives out and the currency it brings in each pass through it.
	RegisterAccountExchange = "exchange"
	// RegisterAccountCashInToClassify holds cash that came into a drawer from
	// outside with only a reason, until someone records what it was.
	RegisterAccountCashInToClassify = "cash_in_to_classify"
)

// RegisterAccountProvider finds the account a Register posting uses in a
// currency, creating it when the business does not have it yet. It is
// implemented by the accounts module and consumed by journal.
type RegisterAccountProvider interface {
	EnsureRegisterAccount(ctx context.Context, ownerID, businessID int64, currency string, account RegisterAccount) (int64, error)
}
