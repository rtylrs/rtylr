package api

import (
	"context"
	"database/sql"
	"fmt"
	"net/http"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/application"
	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/testutil"
	poscashv1 "github.com/voxire/voxie/gen/go/pos/cash/v1"
)

type registerTenant struct {
	businessID int64
	userID     int64
	branchID   int64
	sessionID  int64
}

// seedRegisterTenant creates a cashier with an open session at a new location
// of the given business (creating the business when it does not exist), and
// removes everything it made when the test ends.
func seedRegisterTenant(t *testing.T, db *sql.DB, businessID int64, currency string) registerTenant {
	t.Helper()
	ctx := context.Background()
	suffix := time.Now().UnixNano()
	res, err := db.ExecContext(ctx, `INSERT IGNORE INTO businesses (id, name, owner_id, currency, is_active) VALUES (?, ?, ?, 'USD', TRUE)`,
		businessID, fmt.Sprintf("Register Test %d", businessID), businessID)
	if err != nil {
		t.Fatalf("seed business: %v", err)
	}
	if created, _ := res.RowsAffected(); created == 1 {
		t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM businesses WHERE id = ?`, businessID) })
	}
	exec := func(query string, args ...any) int64 {
		t.Helper()
		res, err := db.ExecContext(ctx, query, args...)
		if err != nil {
			t.Fatalf("seed: %v", err)
		}
		id, _ := res.LastInsertId()
		return id
	}
	userID := exec(`INSERT INTO users (full_name, email, password_hash, business_id) VALUES (?, ?, 'hash', ?)`,
		"Register Cashier", fmt.Sprintf("register-%d-%d@example.test", businessID, suffix), businessID)
	exec(`INSERT INTO authorization_business_members (business_id, user_id, member_type, status) VALUES (?, ?, 'member', 'active')`, businessID, userID)
	branchID := exec(`INSERT INTO pos_locations (owner_id, business_id, name, currency, is_active) VALUES (?, ?, ?, ?, TRUE)`,
		businessID, businessID, fmt.Sprintf("Register-%d", suffix), currency)
	sessionID := exec(`INSERT INTO pos_sessions (owner_id, business_id, location_id, staff_id, opening_cash, status, opened_at)
		VALUES (?, ?, ?, ?, 100.00, 'open', NOW())`, userID, businessID, branchID, userID)
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, `DELETE FROM pos_cash_movements WHERE session_id = ?`, sessionID)
		_, _ = db.ExecContext(ctx, `DELETE FROM pos_sessions WHERE id = ?`, sessionID)
		_, _ = db.ExecContext(ctx, `DELETE FROM pos_locations WHERE id = ?`, branchID)
		_, _ = db.ExecContext(ctx, `DELETE FROM authorization_business_members WHERE business_id = ? AND user_id = ?`, businessID, userID)
		_, _ = db.ExecContext(ctx, `DELETE FROM users WHERE id = ?`, userID)
	})
	return registerTenant{businessID: businessID, userID: userID, branchID: branchID, sessionID: sessionID}
}

func registerCtx(tenant registerTenant, permissions ...string) context.Context {
	scopes := make(map[string][]authorization.Scope, len(permissions))
	for _, permission := range permissions {
		scopes[permission] = []authorization.Scope{{Type: "pos_location", ID: fmt.Sprintf("%d", tenant.branchID)}}
	}
	return auth.WithAuthUser(context.Background(), &auth.AuthUser{
		UserID:     tenant.userID,
		BusinessID: tenant.businessID,
		EffectiveAccess: &authorization.EffectiveAccess{
			Apps: []authorization.EffectiveAppAccess{{
				AppID:            authorization.AppPOS,
				Licensed:         true,
				HasAccess:        true,
				Permissions:      permissions,
				PermissionScopes: scopes,
			}},
		},
	})
}

// alsoScopedTo widens every permission in ctx to one more location, so a test
// reaches the repository's own location guard instead of stopping at the
// handler's scope check.
func alsoScopedTo(ctx context.Context, locationID int64) context.Context {
	user, _ := auth.GetAuthUser(ctx)
	app := &user.EffectiveAccess.Apps[0]
	for permission, scopes := range app.PermissionScopes {
		app.PermissionScopes[permission] = append(scopes, authorization.Scope{Type: "pos_location", ID: fmt.Sprintf("%d", locationID)})
	}
	return ctx
}

func entryRequest(tenant registerTenant, clientEntryID, entryType string, amount float64) *poscashv1.CreateRegisterEntryRequest {
	branch, session := tenant.branchID, tenant.sessionID
	return &poscashv1.CreateRegisterEntryRequest{
		ClientEntryId: &clientEntryID,
		Type:          &entryType,
		BranchId:      &branch,
		SessionId:     &session,
		Amount:        &amount,
	}
}

func countEntries(t *testing.T, db *sql.DB, businessID int64, clientEntryID string) int {
	t.Helper()
	var n int
	if err := db.QueryRow(`SELECT COUNT(*) FROM pos_cash_movements WHERE business_id = ? AND client_entry_id = ?`, businessID, clientEntryID).Scan(&n); err != nil {
		t.Fatal(err)
	}
	return n
}

func TestCreateRegisterEntry_RetryRecordsOnceAndNeverCrossesBusinesses(t *testing.T) {
	db := testutil.OpenDB(t)
	cashAPI := NewCashAPI(application.NewService(context.Background(), infrastructure.NewRepository(db, usdBase)))
	cashAPI.History = &memoryHistory{}
	a := seedRegisterTenant(t, db, testutil.OwnerID, "USD")
	b := seedRegisterTenant(t, db, 991212, "USD")
	ctxA := registerCtx(a, "pos:register:use")
	ctxB := registerCtx(b, "pos:register:use")
	clientEntryID := fmt.Sprintf("entry-%d", time.Now().UnixNano())

	first, err := cashAPI.CreateRegisterEntry(ctxA, entryRequest(a, clientEntryID, "drop", 40.25))
	if err != nil {
		t.Fatalf("first create: %v", err)
	}
	if first.GetDuplicate() {
		t.Fatal("first create reported a duplicate")
	}
	entry := first.GetEntry()
	if entry.GetType() != "drop" || entry.GetReviewStatus() != "pending" || entry.GetPaymentMethod() != "cash" {
		t.Fatalf("unexpected entry %+v", entry)
	}
	if entry.GetCurrency() != "USD" || entry.GetExchangeRate() != "1" || entry.GetBaseAmount() != 40.25 || entry.GetAmount() != 40.25 {
		t.Fatalf("money fields: currency %q rate %q amount %v base %v", entry.GetCurrency(), entry.GetExchangeRate(), entry.GetAmount(), entry.GetBaseAmount())
	}
	if entry.GetRecordedByUserId() != a.userID {
		t.Fatalf("recorded_by_user_id = %d, want %d", entry.GetRecordedByUserId(), a.userID)
	}

	retry, err := cashAPI.CreateRegisterEntry(ctxA, entryRequest(a, clientEntryID, "drop", 40.25))
	if err != nil {
		t.Fatalf("retry: %v", err)
	}
	if !retry.GetDuplicate() || retry.GetEntry().GetId() != entry.GetId() {
		t.Fatalf("retry: duplicate %v id %d, want true %d", retry.GetDuplicate(), retry.GetEntry().GetId(), entry.GetId())
	}
	if n := countEntries(t, db, a.businessID, clientEntryID); n != 1 {
		t.Fatalf("business A has %d rows for one entry", n)
	}

	// The same id from another business is that business's own entry: it must
	// neither be refused nor be answered with business A's row.
	other, err := cashAPI.CreateRegisterEntry(ctxB, entryRequest(b, clientEntryID, "drop", 9))
	if err != nil {
		t.Fatalf("business B create: %v", err)
	}
	if other.GetDuplicate() || other.GetEntry().GetId() == entry.GetId() || other.GetEntry().GetBusinessId() != b.businessID {
		t.Fatalf("business B got %+v", other.GetEntry())
	}

	// Business A cannot record into business B's session or location.
	foreignSession := entryRequest(a, clientEntryID+"-s", "drop", 1)
	foreignSession.SessionId = &b.sessionID
	if _, err := cashAPI.CreateRegisterEntry(ctxA, foreignSession); cashStatus(err) != http.StatusNotFound {
		t.Fatalf("foreign session: got %v", err)
	}
	// Even with its permission scoped to that id, the repository refuses a
	// location of another business.
	foreignBranch := entryRequest(a, clientEntryID+"-l", "drop", 1)
	foreignBranch.BranchId = &b.branchID
	if _, err := cashAPI.CreateRegisterEntry(alsoScopedTo(ctxA, b.branchID), foreignBranch); cashStatus(err) != http.StatusNotFound {
		t.Fatalf("foreign location: got %v", err)
	}
}

// Use the Register records every entry type: a cashier holding only the POS
// can record a paid in with no approval rights, and the manager reviews later.
// The old per-type permissions on their own no longer open the Register.
func TestCreateRegisterEntry_UseTheRegisterRecordsEveryType(t *testing.T) {
	db := testutil.OpenDB(t)
	cashAPI := NewCashAPI(application.NewService(context.Background(), infrastructure.NewRepository(db, usdBase)))
	cashAPI.History = &memoryHistory{}
	a := seedRegisterTenant(t, db, testutil.OwnerID, "USD")
	stamp := time.Now().UnixNano()

	cashier := registerCtx(a, "pos:register:use")
	for _, entryType := range []string{"drop", "cash_out", "cash_in"} {
		if _, err := cashAPI.CreateRegisterEntry(cashier, entryRequest(a, fmt.Sprintf("%s-%d", entryType, stamp), entryType, 5)); err != nil {
			t.Fatalf("%s with Use the Register: %v", entryType, err)
		}
	}

	legacy := registerCtx(a, "pos:cash:view", "pos:cash:drop", "pos:cash:pickup", "pos:cash:approve")
	if _, err := cashAPI.CreateRegisterEntry(legacy, entryRequest(a, fmt.Sprintf("legacy-%d", stamp), "drop", 5)); cashStatus(err) != http.StatusForbidden {
		t.Fatalf("drop with only the legacy cash permissions: got %v", err)
	}
	if _, err := cashAPI.CreateRegisterEntry(registerCtx(a, "pos:cash:view"), entryRequest(a, fmt.Sprintf("view-%d", stamp), "drop", 5)); cashStatus(err) != http.StatusForbidden {
		t.Fatalf("drop with view only: got %v", err)
	}
	for _, retired := range []string{"pickup", "adjustment", "transfer"} {
		if _, err := cashAPI.CreateRegisterEntry(cashier, entryRequest(a, fmt.Sprintf("%s-%d", retired, stamp), retired, 5)); cashStatus(err) != http.StatusBadRequest {
			t.Fatalf("type %q: got %v", retired, err)
		}
	}
}

func TestCreateRegisterEntry_RefusesOtherCurrencyAndThirdDecimal(t *testing.T) {
	db := testutil.OpenDB(t)
	cashAPI := NewCashAPI(application.NewService(context.Background(), infrastructure.NewRepository(db, usdBase)))
	cashAPI.History = &memoryHistory{}
	a := seedRegisterTenant(t, db, testutil.OwnerID, "USD")
	ctxA := registerCtx(a, "pos:register:use")
	stamp := time.Now().UnixNano()

	euro := entryRequest(a, fmt.Sprintf("eur-%d", stamp), "drop", 5)
	currency := "EUR"
	euro.Currency = &currency
	if _, err := cashAPI.CreateRegisterEntry(ctxA, euro); cashStatus(err) != http.StatusBadRequest {
		t.Fatalf("EUR at a USD location: got %v", err)
	}
	if _, err := cashAPI.CreateRegisterEntry(ctxA, entryRequest(a, fmt.Sprintf("mil-%d", stamp), "drop", 1.005)); cashStatus(err) != http.StatusBadRequest {
		t.Fatalf("three decimals: got %v", err)
	}
}

func TestCreateRegisterEntry_LocationInOtherCurrencyKeepsRateUnknown(t *testing.T) {
	db := testutil.OpenDB(t)
	cashAPI := NewCashAPI(application.NewService(context.Background(), infrastructure.NewRepository(db, usdBase)))
	cashAPI.History = &memoryHistory{}
	a := seedRegisterTenant(t, db, 991213, "LBP")
	resp, err := cashAPI.CreateRegisterEntry(registerCtx(a, "pos:register:use"), entryRequest(a, fmt.Sprintf("lbp-%d", time.Now().UnixNano()), "drop", 500000))
	if err != nil {
		t.Fatalf("create: %v", err)
	}
	entry := resp.GetEntry()
	if entry.GetCurrency() != "LBP" || entry.ExchangeRate != nil || entry.BaseAmount != nil {
		t.Fatalf("LBP entry in a USD business: currency %q rate %v base %v", entry.GetCurrency(), entry.ExchangeRate, entry.BaseAmount)
	}
}

func TestLegacyPaidOutAndPaidInStoreCashOutAndCashIn(t *testing.T) {
	db := testutil.OpenDB(t)
	cashAPI := NewCashAPI(application.NewService(context.Background(), infrastructure.NewRepository(db, usdBase)))
	cashAPI.History = &memoryHistory{}
	a := seedRegisterTenant(t, db, testutil.OwnerID, "USD")
	ctxA := registerCtx(a, "pos:cash:pickup", "pos:cash:approve")
	amount := 12.5
	out, err := cashAPI.CashPickup(ctxA, &poscashv1.CashPickupRequest{BranchId: &a.branchID, SessionId: &a.sessionID, Amount: &amount, Reason: "milk"})
	if err != nil {
		t.Fatalf("pickup: %v", err)
	}
	in, err := cashAPI.CashAdjust(ctxA, &poscashv1.CashAdjustRequest{BranchId: &a.branchID, SessionId: &a.sessionID, Amount: &amount, Reason: "change"})
	if err != nil {
		t.Fatalf("adjust: %v", err)
	}
	for id, want := range map[int64]string{out.GetMovementId(): "cash_out", in.GetMovementId(): "cash_in"} {
		var got, review string
		if err := db.QueryRow(`SELECT type, review_status FROM pos_cash_movements WHERE business_id = ? AND id = ?`, a.businessID, id).Scan(&got, &review); err != nil {
			t.Fatal(err)
		}
		if got != want || review != "none" {
			t.Fatalf("movement %d stored as %q/%q, want %q/none", id, got, review, want)
		}
	}
}
