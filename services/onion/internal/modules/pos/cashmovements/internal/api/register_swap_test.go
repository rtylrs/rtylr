package api

import (
	"context"
	"database/sql"
	"fmt"
	"net/http"
	"strings"
	"testing"
	"time"
	"unicode/utf8"

	"github.com/voxire/onion/internal/modules/pos/audit"
	"github.com/voxire/onion/internal/platform/poshistory"
	"github.com/voxire/onion/internal/testutil"
	poscashv1 "github.com/voxire/voxie/gen/go/pos/cash/v1"
)

func swapRequest(tenant registerTenant, outCode string, outAmount float64, inCode string, inAmount float64) *poscashv1.CreateCurrencySwapRequest {
	key := fmt.Sprintf("swap-%d", time.Now().UnixNano())
	branch, session := tenant.branchID, tenant.sessionID
	return &poscashv1.CreateCurrencySwapRequest{
		SwapKey:     &key,
		BranchId:    &branch,
		SessionId:   &session,
		OutCurrency: &outCode,
		OutAmount:   &outAmount,
		InCurrency:  &inCode,
		InAmount:    &inAmount,
	}
}

func countSwapLegs(t *testing.T, db *sql.DB, businessID int64, swapKey string) int {
	t.Helper()
	var n int
	if err := db.QueryRow(`SELECT COUNT(*) FROM pos_cash_movements WHERE business_id = ? AND swap_key = ?`, businessID, swapKey).Scan(&n); err != nil {
		t.Fatal(err)
	}
	return n
}

func swapLines(history *memoryHistory, businessID int64, action string) []poshistory.Event {
	history.mu.Lock()
	defer history.mu.Unlock()
	var out []poshistory.Event
	for _, line := range history.lines {
		if line.BusinessID == businessID && line.Action == action {
			out = append(out, line)
		}
	}
	return out
}

// Ten dollars out of the drawer for 895,000 lira in: two linked entries, one
// leaving the drawer and one coming in, each at its own rate, under the same
// employee, location and session.
func TestALiraForDollarsSwapIsTwoLinkedEntries(t *testing.T) {
	cashAPI, history := currencyAPI(t, lebanonAndKuwait())
	db := testutil.OpenDB(t)
	a := seedRegisterTenant(t, db, testutil.OwnerID, "USD")

	req := swapRequest(a, "USD", 10, "LBP", 895000)
	res, err := cashAPI.CreateCurrencySwap(registerCtx(a, "pos:register:use"), req)
	if err != nil {
		t.Fatalf("swap: %v", err)
	}
	if res.GetDuplicate() {
		t.Fatal("a first swap is not a duplicate")
	}
	out, in := res.GetSwap().GetOutLeg(), res.GetSwap().GetInLeg()
	if out.GetType() != "swap_out" || out.GetCurrency() != "USD" || out.GetAmount() != 10 || out.GetFromPlace() != "drawer" || out.GetToPlace() != "exchange" || out.GetFromPlaceId() != a.sessionID {
		t.Fatalf("out leg %+v", out)
	}
	if in.GetType() != "swap_in" || in.GetCurrency() != "LBP" || in.GetAmount() != 895000 || in.GetExchangeRate() != "89500" || in.GetBaseAmount() != 10 ||
		in.GetFromPlace() != "exchange" || in.GetToPlace() != "drawer" || in.GetToPlaceId() != a.sessionID {
		t.Fatalf("in leg %+v", in)
	}
	for _, leg := range []*poscashv1.CashMovement{out, in} {
		if leg.GetSwapKey() != req.GetSwapKey() || leg.GetSessionId() != a.sessionID || leg.GetBranchId() != a.branchID ||
			leg.GetEmployeeId() != a.userID || leg.GetClientEntryId() != "" || leg.RateFlag != nil {
			t.Fatalf("leg %+v", leg)
		}
	}
	if n := countSwapLegs(t, db, a.businessID, req.GetSwapKey()); n != 2 {
		t.Fatalf("stored %d legs, want 2", n)
	}
	if lines := swapLines(history, a.businessID, poshistory.ActionRegisterEntryRecorded); len(lines) != 2 {
		t.Fatalf("recorded lines %d, want one per leg", len(lines))
	}
	swapped := swapLines(history, a.businessID, poshistory.ActionRegisterCurrencySwapped)
	if len(swapped) != 1 {
		t.Fatalf("swap lines %d, want 1", len(swapped))
	}
	state, ok := swapped[0].After.(swapState)
	if !ok || state.SwapKey != req.GetSwapKey() || state.Out.Amount != "10.00" || state.In.Amount != "895000.00" || state.In.ExchangeRate != "89500" {
		t.Fatalf("swap line %+v", swapped[0].After)
	}
}

// A Kuwaiti dinar leg keeps its fils; a fourth decimal is refused and nothing
// is stored.
func TestAKuwaitiDinarSwapKeepsThreeDecimals(t *testing.T) {
	cashAPI, _ := currencyAPI(t, lebanonAndKuwait())
	db := testutil.OpenDB(t)
	a := seedRegisterTenant(t, db, testutil.OwnerID, "USD")

	res, err := cashAPI.CreateCurrencySwap(registerCtx(a, "pos:register:use"), swapRequest(a, "KWD", 3.075, "USD", 10))
	if err != nil {
		t.Fatalf("swap: %v", err)
	}
	out := res.GetSwap().GetOutLeg()
	// 3.075 KWD / 0.307 = 10.016... USD, rounded to 10.02.
	if out.GetAmount() != 3.075 || out.GetMinorUnits() != 3 || out.GetExchangeRate() != "0.307" || out.GetBaseAmount() != 10.02 {
		t.Fatalf("out leg %+v", out)
	}
	var stored string
	if err := db.QueryRow(`SELECT amount FROM pos_cash_movements WHERE business_id = ? AND swap_key = ? AND type = 'swap_out'`,
		a.businessID, res.GetSwap().GetSwapKey()).Scan(&stored); err != nil {
		t.Fatal(err)
	}
	if stored != "3.075" {
		t.Fatalf("stored %s", stored)
	}

	bad := swapRequest(a, "KWD", 3.0755, "USD", 10)
	if _, err := cashAPI.CreateCurrencySwap(registerCtx(a, "pos:register:use"), bad); cashStatus(err) != http.StatusBadRequest {
		t.Fatalf("a fourth decimal: %v, want 400", err)
	}
	if n := countSwapLegs(t, db, a.businessID, bad.GetSwapKey()); n != 0 {
		t.Fatalf("a refused swap stored %d legs", n)
	}
	// Three decimals are fine for dinars and too many for lira.
	lira := swapRequest(a, "USD", 1, "LBP", 89500.005)
	if _, err := cashAPI.CreateCurrencySwap(registerCtx(a, "pos:register:use"), lira); cashStatus(err) != http.StatusBadRequest {
		t.Fatalf("a third decimal for lira: %v, want 400", err)
	}
	if n := countSwapLegs(t, db, a.businessID, lira.GetSwapKey()); n != 0 {
		t.Fatalf("a refused swap stored %d legs", n)
	}
}

// Retrying a swap with the same key returns the swap first stored, writes no
// new leg and no History line twice.
func TestASwapRetriedWithItsKeyIsRecordedOnce(t *testing.T) {
	quotes := lebanonAndKuwait()
	cashAPI, history := currencyAPI(t, quotes)
	db := testutil.OpenDB(t)
	a := seedRegisterTenant(t, db, testutil.OwnerID, "USD")
	req := swapRequest(a, "USD", 20, "LBP", 1790000)

	first, err := cashAPI.CreateCurrencySwap(registerCtx(a, "pos:register:use"), req)
	if err != nil {
		t.Fatal(err)
	}
	// The rate moves and the business stops taking lira before the till
	// retries: the replay still gets the swap as recorded.
	quotes.rates["LBP"] = "90000"
	delete(quotes.accepted, "LBP")
	second, err := cashAPI.CreateCurrencySwap(registerCtx(a, "pos:register:use"), req)
	if err != nil {
		t.Fatalf("replay: %v", err)
	}
	if !second.GetDuplicate() || second.GetSwap().GetOutLeg().GetId() != first.GetSwap().GetOutLeg().GetId() ||
		second.GetSwap().GetInLeg().GetId() != first.GetSwap().GetInLeg().GetId() ||
		second.GetSwap().GetInLeg().GetExchangeRate() != "89500" {
		t.Fatalf("replay %+v, first %+v", second.GetSwap(), first.GetSwap())
	}
	if n := countSwapLegs(t, db, a.businessID, req.GetSwapKey()); n != 2 {
		t.Fatalf("stored %d legs, want 2", n)
	}
	if lines := swapLines(history, a.businessID, poshistory.ActionRegisterCurrencySwapped); len(lines) != 1 {
		t.Fatalf("swap lines %d, want 1", len(lines))
	}
}

func TestASwapIntoACurrencyTheBusinessDoesNotAcceptIsRefused(t *testing.T) {
	cashAPI, _ := currencyAPI(t, lebanonAndKuwait())
	db := testutil.OpenDB(t)
	a := seedRegisterTenant(t, db, testutil.OwnerID, "USD")
	for _, req := range []*poscashv1.CreateCurrencySwapRequest{
		swapRequest(a, "USD", 10, "EUR", 9),
		swapRequest(a, "EUR", 9, "USD", 10),
	} {
		if _, err := cashAPI.CreateCurrencySwap(registerCtx(a, "pos:register:use"), req); cashStatus(err) != http.StatusBadRequest {
			t.Fatalf("%s for %s: %v, want 400", req.GetOutCurrency(), req.GetInCurrency(), err)
		}
		if n := countSwapLegs(t, db, a.businessID, req.GetSwapKey()); n != 0 {
			t.Fatalf("a refused swap stored %d legs", n)
		}
	}
	same := swapRequest(a, "LBP", 10, "lbp", 10)
	if _, err := cashAPI.CreateCurrencySwap(registerCtx(a, "pos:register:use"), same); cashStatus(err) != http.StatusBadRequest {
		t.Fatalf("a swap within one currency: %v, want 400", err)
	}
}

// One leg at a rate far from the server's is flagged on its own; the other
// leg and the swap stand.
func TestASwapLegFarFromTheServerRateIsFlagged(t *testing.T) {
	cashAPI, history := currencyAPI(t, lebanonAndKuwait())
	a := seedRegisterTenant(t, testutil.OpenDB(t), testutil.OwnerID, "USD")
	req := swapRequest(a, "USD", 10, "LBP", 800000)
	rate := "80000"
	req.InExchangeRate = &rate
	res, err := cashAPI.CreateCurrencySwap(registerCtx(a, "pos:register:use"), req)
	if err != nil {
		t.Fatalf("a gap never refuses a swap: %v", err)
	}
	if res.GetSwap().GetInLeg().GetRateFlag() != "gap" || res.GetSwap().GetOutLeg().RateFlag != nil {
		t.Fatalf("swap %+v", res.GetSwap())
	}
	flags := swapLines(history, a.businessID, poshistory.ActionRegisterRateFlagged)
	if len(flags) != 1 || flags[0].EntityID == nil || *flags[0].EntityID != res.GetSwap().GetInLeg().GetId() {
		t.Fatalf("rate lines %+v", flags)
	}
}

// Business B cannot swap into A's drawer, and the same swap key in B's own
// drawer is B's own swap. Another location of A does not see A's swap either.
func TestSwapsStayInTheirOwnBusinessAndLocation(t *testing.T) {
	cashAPI, _ := currencyAPI(t, lebanonAndKuwait())
	db := testutil.OpenDB(t)
	a := seedRegisterTenant(t, db, testutil.OwnerID, "USD")
	b := seedRegisterTenant(t, db, 991214, "USD")
	elsewhere := seedRegisterTenant(t, db, testutil.OwnerID, "USD")

	reqA := swapRequest(a, "USD", 10, "LBP", 895000)
	first, err := cashAPI.CreateCurrencySwap(registerCtx(a, "pos:register:use"), reqA)
	if err != nil {
		t.Fatal(err)
	}

	stolen := swapRequest(b, "USD", 10, "LBP", 895000)
	stolen.SwapKey = reqA.SwapKey
	stolen.SessionId, stolen.BranchId = reqA.SessionId, reqA.BranchId
	if res, err := cashAPI.CreateCurrencySwap(alsoScopedTo(registerCtx(b, "pos:register:use"), a.branchID), stolen); err == nil {
		t.Fatalf("business B reached A's drawer: %+v", res.GetSwap())
	}
	if n := countSwapLegs(t, db, b.businessID, reqA.GetSwapKey()); n != 0 {
		t.Fatalf("B stored %d legs in A's drawer", n)
	}

	own := swapRequest(b, "USD", 20, "LBP", 1790000)
	own.SwapKey = reqA.SwapKey
	res, err := cashAPI.CreateCurrencySwap(registerCtx(b, "pos:register:use"), own)
	if err != nil {
		t.Fatal(err)
	}
	if res.GetDuplicate() || res.GetSwap().GetOutLeg().GetBusinessId() != b.businessID ||
		res.GetSwap().GetOutLeg().GetId() == first.GetSwap().GetOutLeg().GetId() || res.GetSwap().GetOutLeg().GetAmount() != 20 {
		t.Fatalf("business B swap %+v", res.GetSwap())
	}

	// Another location of A cannot swap into the drawer of A's session.
	into := swapRequest(elsewhere, "USD", 10, "LBP", 895000)
	into.SessionId = reqA.SessionId
	if _, err := cashAPI.CreateCurrencySwap(registerCtx(elsewhere, "pos:register:use"), into); cashStatus(err) != http.StatusNotFound {
		t.Fatalf("a swap into another location's session: %v, want 404", err)
	}
	if n := countSwapLegs(t, db, a.businessID, into.GetSwapKey()); n != 0 {
		t.Fatalf("stored %d legs in another location's session", n)
	}

	replay := swapRequest(elsewhere, "USD", 10, "LBP", 895000)
	replay.SwapKey = reqA.SwapKey
	if _, err := cashAPI.CreateCurrencySwap(registerCtx(elsewhere, "pos:register:use"), replay); cashStatus(err) != http.StatusNotFound {
		t.Fatalf("a replay from another location: %v, want 404", err)
	}
	if n := countSwapLegs(t, db, a.businessID, reqA.GetSwapKey()); n != 2 {
		t.Fatalf("A has %d legs, want 2", n)
	}
}

// A second till at the same location that sends a swap key another session
// already used gets 404, not the other session's swap as its own duplicate:
// those legs count in the other drawer.
func TestASwapReplayedFromAnotherSessionAtTheLocationIsNotFound(t *testing.T) {
	cashAPI, _ := currencyAPI(t, lebanonAndKuwait())
	db := testutil.OpenDB(t)
	a := seedRegisterTenant(t, db, testutil.OwnerID, "USD")
	ctx := context.Background()
	res, err := db.ExecContext(ctx, `INSERT INTO pos_sessions (owner_id, business_id, location_id, staff_id, opening_cash, status, opened_at)
		VALUES (?, ?, ?, ?, 50.00, 'open', NOW())`, a.userID, a.businessID, a.branchID, a.userID)
	if err != nil {
		t.Fatalf("seed second session: %v", err)
	}
	secondSession, _ := res.LastInsertId()
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, `DELETE FROM pos_cash_movements WHERE session_id = ?`, secondSession)
		_, _ = db.ExecContext(ctx, `DELETE FROM pos_sessions WHERE id = ?`, secondSession)
	})

	first := swapRequest(a, "USD", 10, "LBP", 895000)
	if _, err := cashAPI.CreateCurrencySwap(registerCtx(a, "pos:register:use"), first); err != nil {
		t.Fatal(err)
	}
	other := swapRequest(a, "USD", 10, "LBP", 895000)
	other.SwapKey = first.SwapKey
	other.SessionId = &secondSession
	if got, err := cashAPI.CreateCurrencySwap(registerCtx(a, "pos:register:use"), other); cashStatus(err) != http.StatusNotFound {
		t.Fatalf("a replay from another session at the location: %+v, %v, want 404", got.GetSwap(), err)
	}
	if n := countSwapLegs(t, db, a.businessID, first.GetSwapKey()); n != 2 {
		t.Fatalf("legs under the key = %d, want the first session's 2", n)
	}
}

// A swap may hold a longer reason than a History line can. The line keeps its
// start, so the swap is answered and not retried forever; the entries keep
// the whole reason.
func TestASwapWithALongReasonIsRecorded(t *testing.T) {
	cashAPI, _ := currencyAPI(t, lebanonAndKuwait())
	db := testutil.OpenDB(t)
	a := seedRegisterTenant(t, db, testutil.OwnerID, "USD")
	cashAPI.History = audit.NewModule(context.Background(), db).History()
	t.Cleanup(func() { _, _ = db.Exec(`DELETE FROM pos_audit_log WHERE session_id = ?`, a.sessionID) })

	req := swapRequest(a, "USD", 10, "LBP", 895000)
	long := strings.Repeat("é", 300)
	req.Reason = &long
	res, err := cashAPI.CreateCurrencySwap(registerCtx(a, "pos:register:use"), req)
	if err != nil {
		t.Fatalf("swap: %v", err)
	}
	if res.GetSwap().GetOutLeg().GetReason() != long || res.GetSwap().GetInLeg().GetReason() != long {
		t.Fatal("a leg lost part of its reason")
	}
	var shown string
	if err := db.QueryRow(`SELECT reason FROM pos_audit_log WHERE business_id = ? AND session_id = ? AND action = ?`,
		a.businessID, a.sessionID, poshistory.ActionRegisterCurrencySwapped).Scan(&shown); err != nil {
		t.Fatal(err)
	}
	if utf8.RuneCountInString(shown) != maxHistoryReason || !strings.HasPrefix(shown, "éé") || !strings.HasSuffix(shown, "…") {
		t.Fatalf("the line has %d characters: %q", utf8.RuneCountInString(shown), shown)
	}
}
