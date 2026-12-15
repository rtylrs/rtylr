package application

import (
	"testing"

	"github.com/voxire/onion/internal/platform/financeaccounts"
)

func TestRegisterAccountSpecGivesEachLocationItsOwnDrawerAndSafe(t *testing.T) {
	cases := []struct {
		account                 financeaccounts.RegisterAccount
		code, name, accountType string
	}{
		{financeaccounts.RegisterAccount{Kind: financeaccounts.RegisterAccountDrawer, LocationID: 4, LocationName: "Hamra"}, "1050-4", "Register drawer: Hamra", "asset"},
		{financeaccounts.RegisterAccount{Kind: financeaccounts.RegisterAccountDrawer, LocationID: 9}, "1050-9", "Register drawer: location 9", "asset"},
		{financeaccounts.RegisterAccount{Kind: financeaccounts.RegisterAccountSafe, LocationID: 4, LocationName: " Hamra "}, "1060-4", "Safe: Hamra", "asset"},
		{financeaccounts.RegisterAccount{Kind: financeaccounts.RegisterAccountExchange}, "1090", "Currency exchange clearing", "asset"},
		{financeaccounts.RegisterAccount{Kind: financeaccounts.RegisterAccountCashInToClassify}, "2900", "Register cash in, to classify", "liability"},
	}
	for _, tc := range cases {
		code, name, accountType, err := registerAccountSpec(tc.account)
		if err != nil {
			t.Fatalf("%+v: %v", tc.account, err)
		}
		if code != tc.code || name != tc.name || accountType != tc.accountType {
			t.Fatalf("%+v: got %q %q %q, want %q %q %q", tc.account, code, name, accountType, tc.code, tc.name, tc.accountType)
		}
	}
}

func TestRegisterAccountSpecRefusesADrawerOrSafeWithoutItsLocation(t *testing.T) {
	for _, kind := range []string{financeaccounts.RegisterAccountDrawer, financeaccounts.RegisterAccountSafe} {
		if _, _, _, err := registerAccountSpec(financeaccounts.RegisterAccount{Kind: kind}); err == nil {
			t.Fatalf("a %s account without a location was accepted", kind)
		}
	}
	if _, _, _, err := registerAccountSpec(financeaccounts.RegisterAccount{Kind: "bank"}); err == nil {
		t.Fatal("an unknown kind was accepted")
	}
}
