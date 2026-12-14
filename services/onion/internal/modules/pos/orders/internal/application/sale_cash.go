package application

import (
	"context"
	"errors"
	"fmt"

	"github.com/voxire/onion/internal/modules/pos/orders/internal/domain"
	"github.com/voxire/onion/internal/platform/currency"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/poshistory"
)

// WithCurrencyQuotes gives sales in more than one currency their accepted
// currencies, decimals and rates.
func (s *Service) WithCurrencyQuotes(quotes currency.QuoteReader) *Service {
	s.quotes = quotes
	return s
}

// WithHistory records a sale's flagged rates in the POS History.
func (s *Service) WithHistory(history poshistory.Recorder) *Service {
	s.history = history
	return s
}

// decideSaleCash reads where the order was taken and decides its cash lines
// in the location's currency. Every quote is for the business paying.
func (s *Service) decideSaleCash(ctx context.Context, businessID int64, input domain.PaymentInput) (domain.OrderTill, *domain.SaleCash, error) {
	if s.quotes == nil {
		return domain.OrderTill{}, nil, errors.New("pos orders: currency quotes are not configured")
	}
	till, err := s.repo.OrderTill(ctx, businessID, input.OrderID)
	if err != nil {
		return domain.OrderTill{}, nil, err
	}
	// Each currency is quoted once per payment: a quote reads the business's
	// currencies and rates, and a sale may send many lines.
	quotes := map[string]currency.Quote{}
	cash, err := domain.DecideSaleCash(till.LocationCurrency, input.OrderRate, input.Tendered, input.Change, func(code string) (currency.Quote, error) {
		if q, ok := quotes[code]; ok {
			return q, nil
		}
		q, err := s.quotes.Quote(ctx, businessID, code)
		if err != nil {
			return currency.Quote{}, err
		}
		quotes[code] = q
		return q, nil
	})
	if err != nil {
		return domain.OrderTill{}, nil, err
	}
	return till, cash, nil
}

// saleCashFlagState is a flagged cash line as it reads in the History.
type saleCashFlagState struct {
	Flag         string `json:"flag"`
	Direction    string `json:"direction"`
	Currency     string `json:"currency"`
	Amount       string `json:"amount,omitempty"`
	ExchangeRate string `json:"exchange_rate"`
	ServerRate   string `json:"server_exchange_rate,omitempty"`
	GapPercent   string `json:"gap_percent,omitempty"`
}

// saleCashOrderRate is the direction a History line names for the rate the
// order's own currency was valued at, when no cash line in it carried one.
const saleCashOrderRate = "order"

// recordSaleCashFlags writes a History line for every cash line of a paid
// sale whose rate a manager should look at, and one for the order's own rate
// when the till sent it apart from any line. The sale is already paid, so a
// History that cannot be written is logged, not returned: the flags
// themselves are kept on the stored lines either way.
func (s *Service) recordSaleCashFlags(ctx context.Context, businessID int64, input domain.PaymentInput, till domain.OrderTill) {
	if s.history == nil || input.Cash == nil {
		return
	}
	employee := input.RecordedBy
	if till.StaffID != nil && *till.StaffID > 0 {
		employee = *till.StaffID
	}
	orderID := input.OrderID
	flagged := make([]saleCashFlagState, 0, len(input.Cash.Lines)+1)
	orderRateOnLine := false
	for _, line := range input.Cash.Lines {
		if line.Currency == input.Cash.OrderCurrency.Code {
			orderRateOnLine = true
		}
		if line.RateFlag == "" {
			continue
		}
		flagged = append(flagged, saleCashFlagState{
			Flag:         line.RateFlag,
			Direction:    line.Direction,
			Currency:     line.Currency,
			Amount:       line.Amount.Format(line.MinorUnits),
			ExchangeRate: line.ExchangeRate,
			ServerRate:   line.ServerExchangeRate,
		})
	}
	if !orderRateOnLine && input.Cash.OrderRateFlag != "" {
		flagged = append(flagged, saleCashFlagState{
			Flag:         input.Cash.OrderRateFlag,
			Direction:    saleCashOrderRate,
			Currency:     input.Cash.OrderCurrency.Code,
			ExchangeRate: input.Cash.OrderRate,
			ServerRate:   input.Cash.OrderServerRate,
		})
	}
	for _, state := range flagged {
		if state.ServerRate != "" {
			if gap, err := currency.RateGapPercent(state.ExchangeRate, state.ServerRate); err == nil {
				state.GapPercent = gap.FloatString(2)
			}
		}
		event := poshistory.Event{
			BusinessID:       businessID,
			BranchID:         till.LocationID,
			SessionID:        till.SessionID,
			EmployeeID:       employee,
			RecordedByUserID: input.RecordedBy,
			Action:           poshistory.ActionSaleCashRateFlagged,
			EntityType:       poshistory.EntityOrder,
			EntityID:         &orderID,
			Reason:           state.Flag,
			After:            state,
			Key:              fmt.Sprintf("%s:%d:%s:%s", poshistory.ActionSaleCashRateFlagged, orderID, state.Direction, state.Currency),
		}
		if err := s.history.Record(ctx, event); err != nil {
			logger.Ctx(ctx).Error("Failed to record a sale's flagged rate in the POS History",
				logger.Error(err), logger.Any("order_id", orderID), logger.Any("currency", state.Currency))
		}
	}
}
