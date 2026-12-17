package api

import (
	"context"
	"errors"
	"net/http"
	"time"

	"github.com/voxire/onion/internal/modules/pos/storecredit/internal/application"
	"github.com/voxire/onion/internal/modules/pos/storecredit/internal/domain"
	"github.com/voxire/onion/internal/platform/currency"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/platform/posoperator"
	posstatementv1 "github.com/voxire/voxie/gen/go/pos/customer_statement/v1"
)

// StatementAPI serves a customer's statement to a till under Use the
// Register.
type StatementAPI struct {
	Service *application.StatementService
	Gate    *posoperator.Gate
}

func (a *StatementAPI) GetCustomerStatement(ctx context.Context, req *posstatementv1.GetCustomerStatementRequest) (*posstatementv1.GetCustomerStatementResponse, error) {
	businessID, _, err := a.Gate.AuthorizeRead(ctx, req.GetLocationId())
	if err != nil {
		return nil, err
	}
	from, err := time.Parse(time.DateOnly, req.GetFrom())
	if err != nil {
		return nil, onekiterrors.New(http.StatusBadRequest, "from must be a date such as 2026-12-01")
	}
	var to time.Time
	if raw := req.GetTo(); raw != "" {
		if to, err = time.Parse(time.DateOnly, raw); err != nil {
			return nil, onekiterrors.New(http.StatusBadRequest, "to must be a date such as 2026-12-31")
		}
	}

	statement, err := a.Service.Statement(ctx, businessID, req.GetCustomerId(), from, to)
	switch {
	case errors.Is(err, domain.ErrInvalid):
		return nil, onekiterrors.New(http.StatusBadRequest, "The period must start before it ends, and end before the year 9000")
	case errors.Is(err, domain.ErrCustomerNotFound):
		return nil, onekiterrors.New(http.StatusNotFound, "Customer not found")
	case errors.Is(err, domain.ErrStatementTooLong):
		return nil, onekiterrors.New(http.StatusUnprocessableEntity, "Too many lines for one statement: choose a shorter period")
	case errors.Is(err, domain.ErrStatementMismatch):
		return nil, onekiterrors.New(http.StatusConflict, "This statement does not match Finance. Check the customer's invoices in Finance.")
	case err != nil:
		logger.Ctx(ctx).Error("pos could not read a customer statement", logger.Any("business_id", businessID), logger.Error(err))
		return nil, onekiterrors.New(http.StatusInternalServerError, "Failed to read the statement")
	}

	out := &posstatementv1.GetCustomerStatementResponse{
		CustomerName: statement.Name, CustomerPhone: statement.Phone,
		Statements: make([]*posstatementv1.CurrencyStatement, 0, len(statement.Statements)),
	}
	for _, s := range statement.Statements {
		format := amountFormat(s.Currency)
		lines := make([]*posstatementv1.StatementLine, 0, len(s.Lines))
		for _, l := range s.Lines {
			lines = append(lines, &posstatementv1.StatementLine{
				Date: l.Date.Format(time.DateOnly), Kind: l.Kind, Number: l.Number, Cancelled: l.Cancelled, Method: l.Method,
				Amount: format(l.Amount), Balance: format(l.Balance),
			})
		}
		out.Statements = append(out.Statements, &posstatementv1.CurrencyStatement{
			Currency: s.Currency, OpeningBalance: format(s.Opening), ClosingBalance: format(s.Closing),
			Owed: format(s.Owed), StoreCredit: format(s.Credit), Lines: lines,
		})
	}
	return out, nil
}

// amountFormat writes amounts with the currency's own decimals. An amount
// with more, such as an invoice for half a yen, keeps all of them, so the
// printed lines always add up to the printed balance.
func amountFormat(code string) func(currency.Amount) string {
	minor := 2
	if cur, ok := currency.Lookup(code); ok {
		minor = cur.MinorUnits
	}
	return func(a currency.Amount) string {
		if !a.Fits(minor) {
			return a.String()
		}
		return a.Format(minor)
	}
}
