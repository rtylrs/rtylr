package api

import (
	"context"
	"fmt"
	"net/http"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/application"
	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/poshistory"
	"github.com/voxire/onion/internal/testutil"
	poscashv1 "github.com/voxire/voxie/gen/go/pos/cash/v1"
)

// lebanonAndKuwait is a USD business that accepts the lira at 89500 and the
// Kuwaiti dinar at 0.307 (1 USD buys 0.307 KWD).
func lebanonAndKuwait() *fakeQuotes {
	return &fakeQuotes{
		base:     "USD",
		accepted: map[string]int{"LBP": 2, "KWD": 3},
		rates:    map[string]string{"LBP": "89500", "KWD": "0.307"},
	}
}

func currencyAPI(t *testing.T, quotes *fakeQuotes) (*CashAPI, *memoryHistory) {
	t.Helper()
	db := testutil.OpenDB(t)
	cashAPI := NewCashAPI(application.NewService(context.Background(), infrastructure.NewRepository(db), quotes))
	history := &memoryHistory{}
	cashAPI.History = history
	return cashAPI, history
}

func entryIn(tenant registerTenant, code string, amount float64, rate string) *poscashv1.CreateRegisterEntryRequest {
	req := entryRequest(tenant, fmt.Sprintf("cur-%s-%d", code, time.Now().UnixNano()), "cash_out", amount)
	req.Currency = &code
	if rate != "" {
		req.ExchangeRate = &rate
	}
	return req
}

func storedAmounts(t *testing.T, tenant registerTenant, clientEntryID string) (amount, base string) {
	t.Helper()
	db := testutil.OpenDB(t)
	var baseAmount *string
	if err := db.QueryRow(`SELECT amount, base_amount FROM pos_cash_movements WHERE business_id = ? AND client_entry_id = ?`,
		tenant.businessID, clientEntryID).Scan(&amount, &baseAmount); err != nil {
		t.Fatal(err)
	}
	if baseAmount != nil {
		base = *baseAmount
	}
	return amount, base
}

func TestALiraEntryAtTheServerRateIsConvertedAndRounded(t *testing.T) {
	cashAPI, history := currencyAPI(t, lebanonAndKuwait())
	a := seedRegisterTenant(t, testutil.OpenDB(t), testutil.OwnerID, "USD")

	// 100,000 LBP / 89500 = 1.1173... USD, rounded to 1.12.
	req := entryIn(a, "LBP", 100000, "")
	res, err := cashAPI.CreateRegisterEntry(registerCtx(a, "pos:register:use"), req)
	if err != nil {
		t.Fatalf("create: %v", err)
	}
	e := res.GetEntry()
	if e.GetCurrency() != "LBP" || e.GetExchangeRate() != "89500" || e.GetBaseAmount() != 1.12 || e.GetMinorUnits() != 2 || e.GetBaseMinorUnits() != 2 {
		t.Fatalf("entry %+v", e)
	}
	if e.ServerExchangeRate != nil || e.RateFlag != nil {
		t.Fatalf("an online entry at the server rate needs no look: server %v flag %v", e.ServerExchangeRate, e.RateFlag)
	}
	amount, base := storedAmounts(t, a, req.GetClientEntryId())
	if amount != "100000.000" || base != "1.120" {
		t.Fatalf("stored amount %s base %s", amount, base)
	}
	if lines := history.forEntity(a.businessID, e.GetId()); len(lines) != 1 {
		t.Fatalf("history lines %d, want only the entry's", len(lines))
	}
}

func TestALargeLiraPayoutKeepsEveryDigit(t *testing.T) {
	cashAPI, _ := currencyAPI(t, lebanonAndKuwait())
	a := seedRegisterTenant(t, testutil.OpenDB(t), testutil.OwnerID, "USD")
	// 8,950,000,895.50 LBP fitted decimal(18,2) before and still fits; it is
	// 100,000.0100055... USD, rounded to 100,000.01.
	req := entryIn(a, "LBP", 8950000895.5, "")
	res, err := cashAPI.CreateRegisterEntry(registerCtx(a, "pos:register:use"), req)
	if err != nil {
		t.Fatalf("create: %v", err)
	}
	if res.GetEntry().GetBaseAmount() != 100000.01 {
		t.Fatalf("base %v", res.GetEntry().GetBaseAmount())
	}
	amount, _ := storedAmounts(t, a, req.GetClientEntryId())
	if amount != "8950000895.500" {
		t.Fatalf("stored %s", amount)
	}
}

func TestAKuwaitiDinarEntryKeepsThreeDecimals(t *testing.T) {
	cashAPI, _ := currencyAPI(t, lebanonAndKuwait())
	a := seedRegisterTenant(t, testutil.OpenDB(t), testutil.OwnerID, "USD")

	// 1.005 KWD / 0.307 = 3.2736... USD, rounded to 3.27.
	req := entryIn(a, "KWD", 1.005, "")
	res, err := cashAPI.CreateRegisterEntry(registerCtx(a, "pos:register:use"), req)
	if err != nil {
		t.Fatalf("create: %v", err)
	}
	e := res.GetEntry()
	if e.GetAmount() != 1.005 || e.GetMinorUnits() != 3 || e.GetExchangeRate() != "0.307" || e.GetBaseAmount() != 3.27 {
		t.Fatalf("entry %+v", e)
	}
	amount, base := storedAmounts(t, a, req.GetClientEntryId())
	if amount != "1.005" || base != "3.270" {
		t.Fatalf("stored amount %s base %s", amount, base)
	}
}

func TestAThirdDecimalIsRefusedForATwoDecimalCurrency(t *testing.T) {
	cashAPI, _ := currencyAPI(t, lebanonAndKuwait())
	a := seedRegisterTenant(t, testutil.OpenDB(t), testutil.OwnerID, "USD")
	for _, code := range []string{"USD", "LBP"} {
		_, err := cashAPI.CreateRegisterEntry(registerCtx(a, "pos:register:use"), entryIn(a, code, 1.005, ""))
		if status := cashStatus(err); status != http.StatusBadRequest {
			t.Fatalf("%s 1.005: status %d (%v), want 400", code, status, err)
		}
	}
	_, err := cashAPI.CreateRegisterEntry(registerCtx(a, "pos:register:use"), entryIn(a, "KWD", 1.0005, ""))
	if status := cashStatus(err); status != http.StatusBadRequest {
		t.Fatalf("KWD 1.0005: status %d (%v), want 400", status, err)
	}
}

func TestACurrencyTheBusinessDoesNotAcceptIsRefused(t *testing.T) {
	cashAPI, _ := currencyAPI(t, lebanonAndKuwait())
	a := seedRegisterTenant(t, testutil.OpenDB(t), testutil.OwnerID, "USD")
	req := entryIn(a, "EUR", 10, "0.92")
	_, err := cashAPI.CreateRegisterEntry(registerCtx(a, "pos:register:use"), req)
	if status := cashStatus(err); status != http.StatusBadRequest {
		t.Fatalf("EUR: status %d (%v), want 400", status, err)
	}
	if n := countEntries(t, testutil.OpenDB(t), a.businessID, req.GetClientEntryId()); n != 0 {
		t.Fatalf("a refused entry was stored %d times", n)
	}
}

func TestTheLocationsOwnCurrencyIsTakenEvenWhenNotInTheList(t *testing.T) {
	cashAPI, _ := currencyAPI(t, &fakeQuotes{base: "USD"})
	a := seedRegisterTenant(t, testutil.OpenDB(t), testutil.OwnerID, "LBP")
	// No currency sent: the location's. No rate known anywhere: recorded,
	// with the rate unknown and marked for a look.
	req := entryRequest(a, fmt.Sprintf("loc-%d", time.Now().UnixNano()), "drop", 89500)
	res, err := cashAPI.CreateRegisterEntry(registerCtx(a, "pos:register:use"), req)
	if err != nil {
		t.Fatalf("create: %v", err)
	}
	e := res.GetEntry()
	if e.GetCurrency() != "LBP" || e.ExchangeRate != nil || e.BaseAmount != nil || e.GetRateFlag() != "no_server_rate" {
		t.Fatalf("entry %+v", e)
	}
}

func TestAnOfflineRateFarFromTheServerIsKeptAndFlaggedNeverRefused(t *testing.T) {
	quotes := lebanonAndKuwait()
	cashAPI, history := currencyAPI(t, quotes)
	a := seedRegisterTenant(t, testutil.OpenDB(t), testutil.OwnerID, "USD")

	// The till still had 80000; the server has 89500 now: a 10.6% gap.
	req := entryIn(a, "LBP", 800000, "80000.00")
	res, err := cashAPI.CreateRegisterEntry(registerCtx(a, "pos:register:use"), req)
	if err != nil {
		t.Fatalf("a big gap must never refuse the entry: %v", err)
	}
	e := res.GetEntry()
	if e.GetExchangeRate() != "80000" || e.GetServerExchangeRate() != "89500" || e.GetRateFlag() != "gap" || e.GetBaseAmount() != 10 {
		t.Fatalf("entry %+v", e)
	}
	lines := history.forEntity(a.businessID, e.GetId())
	if len(lines) != 2 || lines[1].Action != poshistory.ActionRegisterRateFlagged || lines[1].Reason != "gap" {
		t.Fatalf("history %+v", lines)
	}
	state, ok := lines[1].After.(rateFlagState)
	if !ok || state.GapPercent != "10.61" || state.ExchangeRate != "80000" || state.ServerRate != "89500" {
		t.Fatalf("rate line %+v", lines[1].After)
	}

	// Inside the threshold: kept, compared, not flagged.
	near := entryIn(a, "LBP", 89000, "89000")
	res, err = cashAPI.CreateRegisterEntry(registerCtx(a, "pos:register:use"), near)
	if err != nil {
		t.Fatal(err)
	}
	if res.GetEntry().GetServerExchangeRate() != "89500" || res.GetEntry().RateFlag != nil {
		t.Fatalf("near entry %+v", res.GetEntry())
	}

	// The business's own threshold decides: at 0.5%, the same 0.56% gap is flagged.
	quotes.threshold = "0.5"
	res, err = cashAPI.CreateRegisterEntry(registerCtx(a, "pos:register:use"), entryIn(a, "LBP", 89000, "89000"))
	if err != nil {
		t.Fatal(err)
	}
	if res.GetEntry().GetRateFlag() != "gap" {
		t.Fatalf("0.56%% over a 0.5%% threshold must be flagged: %+v", res.GetEntry())
	}
}

func TestAKuwaitiTillRateBelowOneIsCompared(t *testing.T) {
	cashAPI, _ := currencyAPI(t, lebanonAndKuwait())
	a := seedRegisterTenant(t, testutil.OpenDB(t), testutil.OwnerID, "USD")
	// 0.290 against 0.307 is a 5.54% gap, above the default 5%.
	res, err := cashAPI.CreateRegisterEntry(registerCtx(a, "pos:register:use"), entryIn(a, "KWD", 2.9, "0.290"))
	if err != nil {
		t.Fatal(err)
	}
	e := res.GetEntry()
	if e.GetExchangeRate() != "0.29" || e.GetRateFlag() != "gap" || e.GetBaseAmount() != 10 {
		t.Fatalf("entry %+v", e)
	}
}

func TestAReplayReturnsTheEntryAsFirstStoredEvenAfterTheCurrencyIsRemoved(t *testing.T) {
	quotes := lebanonAndKuwait()
	cashAPI, history := currencyAPI(t, quotes)
	a := seedRegisterTenant(t, testutil.OpenDB(t), testutil.OwnerID, "USD")
	req := entryIn(a, "KWD", 2.9, "0.290")

	first, err := cashAPI.CreateRegisterEntry(registerCtx(a, "pos:register:use"), req)
	if err != nil {
		t.Fatal(err)
	}
	// The rate moves and the business stops taking KWD before the till
	// retries: the replay still gets the entry as recorded.
	quotes.rates["KWD"] = "0.31"
	delete(quotes.accepted, "KWD")
	second, err := cashAPI.CreateRegisterEntry(registerCtx(a, "pos:register:use"), req)
	if err != nil {
		t.Fatalf("replay: %v", err)
	}
	if !second.GetDuplicate() || second.GetEntry().GetId() != first.GetEntry().GetId() ||
		second.GetEntry().GetServerExchangeRate() != "0.307" || second.GetEntry().GetBaseAmount() != first.GetEntry().GetBaseAmount() {
		t.Fatalf("replay %+v, first %+v", second.GetEntry(), first.GetEntry())
	}
	if n := countEntries(t, testutil.OpenDB(t), a.businessID, req.GetClientEntryId()); n != 1 {
		t.Fatalf("stored %d times", n)
	}
	if lines := history.forEntity(a.businessID, first.GetEntry().GetId()); len(lines) != 2 {
		t.Fatalf("history lines %d, want the entry and its rate flag once each", len(lines))
	}
}

func TestQuotesAndEntriesStayInTheirOwnBusiness(t *testing.T) {
	quotes := lebanonAndKuwait()
	cashAPI, _ := currencyAPI(t, quotes)
	db := testutil.OpenDB(t)
	a := seedRegisterTenant(t, db, testutil.OwnerID, "USD")
	b := seedRegisterTenant(t, db, 991213, "USD")
	clientEntryID := fmt.Sprintf("cross-%d", time.Now().UnixNano())

	reqA := entryIn(a, "LBP", 89500, "")
	reqA.ClientEntryId = &clientEntryID
	first, err := cashAPI.CreateRegisterEntry(registerCtx(a, "pos:register:use"), reqA)
	if err != nil {
		t.Fatal(err)
	}
	// Business B sends the same client id into A's session: refused, and A's
	// entry is neither returned nor touched.
	stolen := entryIn(b, "LBP", 89500, "")
	stolen.ClientEntryId = &clientEntryID
	stolen.SessionId = reqA.SessionId
	stolen.BranchId = reqA.BranchId
	if res, err := cashAPI.CreateRegisterEntry(alsoScopedTo(registerCtx(b, "pos:register:use"), a.branchID), stolen); err == nil {
		t.Fatalf("business B reached A's session: %+v", res.GetEntry())
	}
	// In its own session, B records its own entry under the same client id.
	own := entryIn(b, "LBP", 179000, "")
	own.ClientEntryId = &clientEntryID
	res, err := cashAPI.CreateRegisterEntry(registerCtx(b, "pos:register:use"), own)
	if err != nil {
		t.Fatal(err)
	}
	if res.GetDuplicate() || res.GetEntry().GetId() == first.GetEntry().GetId() || res.GetEntry().GetBusinessId() != b.businessID || res.GetEntry().GetBaseAmount() != 2 {
		t.Fatalf("business B entry %+v", res.GetEntry())
	}
	for _, asked := range quotes.askedFor {
		if asked != a.businessID && asked != b.businessID {
			t.Fatalf("quote asked for business %d", asked)
		}
	}
	if quotes.askedFor[0] != a.businessID || quotes.askedFor[len(quotes.askedFor)-1] != b.businessID {
		t.Fatalf("quotes asked for %v", quotes.askedFor)
	}
}

func TestABadTillRateIsRefused(t *testing.T) {
	cashAPI, _ := currencyAPI(t, lebanonAndKuwait())
	a := seedRegisterTenant(t, testutil.OpenDB(t), testutil.OwnerID, "USD")
	for _, rate := range []string{"0", "-1", "1e5", "abc", "1.12345678901", "123456789012345"} {
		_, err := cashAPI.CreateRegisterEntry(registerCtx(a, "pos:register:use"), entryIn(a, "LBP", 100, rate))
		if status := cashStatus(err); status != http.StatusBadRequest {
			t.Fatalf("rate %q: status %d (%v), want 400", rate, status, err)
		}
	}
}

func TestAReplayFromAnotherLocationOfTheBusinessDoesNotSeeTheEntry(t *testing.T) {
	cashAPI, _ := currencyAPI(t, lebanonAndKuwait())
	db := testutil.OpenDB(t)
	first := seedRegisterTenant(t, db, testutil.OwnerID, "USD")
	second := seedRegisterTenant(t, db, testutil.OwnerID, "USD")
	req := entryIn(first, "LBP", 89500, "")
	if _, err := cashAPI.CreateRegisterEntry(registerCtx(first, "pos:register:use"), req); err != nil {
		t.Fatal(err)
	}

	// A cashier allowed only at the second location sends the same client
	// entry id: the entry stored at the first location stays hidden.
	replay := entryIn(second, "LBP", 89500, "")
	replay.ClientEntryId = req.ClientEntryId
	res, err := cashAPI.CreateRegisterEntry(registerCtx(second, "pos:register:use"), replay)
	if cashStatus(err) != http.StatusNotFound {
		t.Fatalf("replay from another location: %+v, %v", res, err)
	}
	if n := countEntries(t, db, first.businessID, req.GetClientEntryId()); n != 1 {
		t.Fatalf("stored %d times", n)
	}
}
