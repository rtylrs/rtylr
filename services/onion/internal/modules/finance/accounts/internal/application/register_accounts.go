package application

import (
	"context"
	"fmt"
	"strconv"
	"strings"
	"unicode/utf8"

	"github.com/voxire/onion/internal/platform/financeaccounts"
)

// Register account codes. A drawer and a safe get one account per location,
// so each location's cash is its own account; the location id follows the
// code so two locations never share one.
const (
	registerDrawerCode           = "1050"
	registerSafeCode             = "1060"
	registerExchangeCode         = "1090"
	registerCashInToClassifyCode = "2900"
)

// EnsureRegisterAccount finds the account a Register posting uses in the
// currency, creating it when the business has none. A business that already
// keeps an account under the code keeps using its own.
func (s *Service) EnsureRegisterAccount(ctx context.Context, ownerID, businessID int64, currency string, account financeaccounts.RegisterAccount) (int64, error) {
	if currency == "" {
		currency = "USD"
	}
	code, name, accountType, err := registerAccountSpec(account)
	if err != nil {
		return 0, err
	}
	id, created, err := s.repo.EnsureLedgerAccount(ctx, ownerID, businessID, code, name, accountType, currency)
	if err != nil {
		return 0, err
	}
	if created {
		invalidateAccountsScope(ctx, businessID)
	}
	return id, nil
}

func registerAccountSpec(account financeaccounts.RegisterAccount) (code, name, accountType string, err error) {
	switch account.Kind {
	case financeaccounts.RegisterAccountDrawer, financeaccounts.RegisterAccountSafe:
		if account.LocationID <= 0 {
			return "", "", "", fmt.Errorf("a %s account needs its location", account.Kind)
		}
		location := strings.TrimSpace(account.LocationName)
		if location == "" {
			location = "location " + strconv.FormatInt(account.LocationID, 10)
		}
		suffix := "-" + strconv.FormatInt(account.LocationID, 10)
		if account.Kind == financeaccounts.RegisterAccountDrawer {
			return registerDrawerCode + suffix, accountName("Register drawer: ", location), "asset", nil
		}
		return registerSafeCode + suffix, accountName("Safe: ", location), "asset", nil
	case financeaccounts.RegisterAccountExchange:
		return registerExchangeCode, "Currency exchange clearing", "asset", nil
	case financeaccounts.RegisterAccountCashInToClassify:
		return registerCashInToClassifyCode, "Register cash in, to classify", "liability", nil
	default:
		return "", "", "", fmt.Errorf("unknown Register account %q", account.Kind)
	}
}

// maxAccountNameChars is finance_accounts.name, varchar(255): characters, not
// bytes, so Arabic names fit as well as Latin ones.
const maxAccountNameChars = 255

// accountName joins the prefix and the location name, cutting the location
// name so the whole fits the column. A location name may itself be 255
// characters, and a name that does not fit would fail every posting there.
func accountName(prefix, location string) string {
	room := maxAccountNameChars - utf8.RuneCountInString(prefix)
	if runes := []rune(location); len(runes) > room {
		location = strings.TrimSpace(string(runes[:room]))
	}
	return prefix + location
}
