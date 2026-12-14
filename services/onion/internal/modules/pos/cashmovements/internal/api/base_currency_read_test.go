package api

import (
	"context"
	"fmt"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/application"
	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

// The base currency is Organization's to give: an entry records whatever the
// reader returns, never a value read from the businesses table directly.
func TestRegisterEntryRecordsTheBaseCurrencyOrganizationGives(t *testing.T) {
	db := testutil.OpenDB(t)
	var askedFor int64
	lira := func(_ context.Context, businessID int64) (string, error) {
		askedFor = businessID
		return "LBP", nil
	}
	cashAPI := NewCashAPI(application.NewService(context.Background(), infrastructure.NewRepository(db, lira)))
	cashAPI.History = &memoryHistory{}
	a := seedRegisterTenant(t, db, testutil.OwnerID, "USD")

	res, err := cashAPI.CreateRegisterEntry(registerCtx(a, "pos:register:use"), entryRequest(a, fmt.Sprintf("base-%d", time.Now().UnixNano()), "drop", 12))
	if err != nil {
		t.Fatalf("create: %v", err)
	}
	e := res.GetEntry()
	if askedFor != a.businessID {
		t.Fatalf("reader asked for business %d, want %d", askedFor, a.businessID)
	}
	if e.GetCurrency() != "USD" || e.GetBaseCurrency() != "LBP" || e.ExchangeRate != nil || e.BaseAmount != nil {
		t.Fatalf("currency %q base %q rate %v base amount %v", e.GetCurrency(), e.GetBaseCurrency(), e.ExchangeRate, e.BaseAmount)
	}
}
