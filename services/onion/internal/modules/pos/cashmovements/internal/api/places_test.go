package api

import (
	"context"
	"fmt"
	"net/http"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/application"
	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
	poscashv1 "github.com/voxire/voxie/gen/go/pos/cash/v1"
)

func safeBalances(t *testing.T, cashAPI *CashAPI, ctx context.Context, locationID int64) map[string]float64 {
	t.Helper()
	res, err := cashAPI.ListSafeBalances(ctx, &poscashv1.ListSafeBalancesRequest{LocationId: &locationID})
	if err != nil {
		t.Fatalf("safe balances: %v", err)
	}
	out := map[string]float64{}
	for _, b := range res.GetBalances() {
		out[b.GetCurrency()] = b.GetAmount()
	}
	return out
}

func TestRegisterEntriesMoveCashBetweenDrawerAndSafe(t *testing.T) {
	db := testutil.OpenDB(t)
	cashAPI := NewCashAPI(application.NewService(context.Background(), infrastructure.NewRepository(db), usdBase))
	cashAPI.History = &memoryHistory{}
	a := seedRegisterTenant(t, db, testutil.OwnerID, "USD")
	ctx := registerCtx(a, "pos:cash:view", "pos:register:use")
	id := func(kind string) string { return fmt.Sprintf("%s-%d", kind, time.Now().UnixNano()) }

	drop, err := cashAPI.CreateRegisterEntry(ctx, entryRequest(a, id("drop"), "drop", 60))
	if err != nil {
		t.Fatalf("drop: %v", err)
	}
	e := drop.GetEntry()
	if e.GetFromPlace() != "drawer" || e.GetFromPlaceId() != a.sessionID || e.GetToPlace() != "safe" || e.GetToPlaceId() != a.branchID {
		t.Fatalf("drop places %s/%d -> %s/%d", e.GetFromPlace(), e.GetFromPlaceId(), e.GetToPlace(), e.GetToPlaceId())
	}

	topUp := entryRequest(a, id("topup"), "cash_in", 15.5)
	safe := "safe"
	topUp.Source = &safe
	in, err := cashAPI.CreateRegisterEntry(ctx, topUp)
	if err != nil {
		t.Fatalf("top-up: %v", err)
	}
	if e := in.GetEntry(); e.GetFromPlace() != "safe" || e.GetFromPlaceId() != a.branchID || e.GetToPlace() != "drawer" || e.GetToPlaceId() != a.sessionID {
		t.Fatalf("top-up places %s/%d -> %s/%d", e.GetFromPlace(), e.GetFromPlaceId(), e.GetToPlace(), e.GetToPlaceId())
	}

	out, err := cashAPI.CreateRegisterEntry(ctx, entryRequest(a, id("out"), "cash_out", 9))
	if err != nil {
		t.Fatalf("cash out: %v", err)
	}
	if e := out.GetEntry(); e.GetFromPlace() != "drawer" || e.GetToPlace() != "outside" || e.ToPlaceId != nil {
		t.Fatalf("cash out places %s -> %s (%v)", e.GetFromPlace(), e.GetToPlace(), e.ToPlaceId)
	}

	if got := safeBalances(t, cashAPI, ctx, a.branchID); len(got) != 1 || got["USD"] != 44.5 {
		t.Fatalf("safe balances %v, want USD 44.5", got)
	}
}

func TestSafeBalancesNeverCrossBusinesses(t *testing.T) {
	db := testutil.OpenDB(t)
	cashAPI := NewCashAPI(application.NewService(context.Background(), infrastructure.NewRepository(db), usdBase))
	cashAPI.History = &memoryHistory{}
	a := seedRegisterTenant(t, db, testutil.OwnerID, "USD")
	b := seedRegisterTenant(t, db, 991212, "USD")
	ctxA := registerCtx(a, "pos:cash:view", "pos:register:use")
	ctxB := registerCtx(b, "pos:cash:view", "pos:register:use")

	if _, err := cashAPI.CreateRegisterEntry(ctxA, entryRequest(a, fmt.Sprintf("a-%d", time.Now().UnixNano()), "drop", 25)); err != nil {
		t.Fatalf("drop in A: %v", err)
	}

	// B asking for A's location is told it does not exist.
	_, err := cashAPI.ListSafeBalances(ctxB, &poscashv1.ListSafeBalancesRequest{LocationId: &a.branchID})
	if cashStatus(err) != http.StatusNotFound {
		t.Fatalf("B reading A's safe: %v, want 404", err)
	}
	// B's own safe holds nothing of A's.
	if got := safeBalances(t, cashAPI, ctxB, b.branchID); len(got) != 0 {
		t.Fatalf("B's safe %v, want empty", got)
	}
	// B cannot drop into A's safe by naming A's location with its own session.
	req := entryRequest(b, fmt.Sprintf("b-%d", time.Now().UnixNano()), "drop", 5)
	req.BranchId = &a.branchID
	if _, err := cashAPI.CreateRegisterEntry(ctxB, req); err == nil {
		t.Fatal("B dropped into A's safe")
	}
	if got := safeBalances(t, cashAPI, ctxA, a.branchID); got["USD"] != 25 {
		t.Fatalf("A's safe %v, want USD 25", got)
	}
}

func TestDropRefusesAnotherLocationOfTheSameBusiness(t *testing.T) {
	db := testutil.OpenDB(t)
	cashAPI := NewCashAPI(application.NewService(context.Background(), infrastructure.NewRepository(db), usdBase))
	cashAPI.History = &memoryHistory{}
	a := seedRegisterTenant(t, db, testutil.OwnerID, "USD")
	other := seedRegisterTenant(t, db, testutil.OwnerID, "USD")
	// Scoped to both locations, so the session's own location guard is what
	// refuses the entry.
	ctx := alsoScopedTo(registerCtx(a, "pos:register:use"), other.branchID)

	req := entryRequest(a, fmt.Sprintf("x-%d", time.Now().UnixNano()), "drop", 5)
	req.BranchId = &other.branchID
	_, err := cashAPI.CreateRegisterEntry(ctx, req)
	if cashStatus(err) != http.StatusNotFound {
		t.Fatalf("drop from a session into another location's safe: %v, want 404", err)
	}
}
