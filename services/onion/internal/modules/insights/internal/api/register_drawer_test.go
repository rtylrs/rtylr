package api

import (
	"context"
	"database/sql"
	"fmt"
	"math"
	"net/http"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/insights/internal/application"
	"github.com/voxire/onion/internal/testutil"
	insightsregisterv1 "github.com/voxire/voxie/gen/go/insights/register/v1"
)

func insertDrawerSession(
	t *testing.T,
	db *sql.DB,
	businessID, locationID, staffID int64,
	posUserID *int64,
	status string,
	cashDiff *string,
	openedAt time.Time,
	closedAt *time.Time,
) int64 {
	t.Helper()
	var puVal, diffVal, closedVal any
	if posUserID != nil {
		puVal = *posUserID
	}
	if cashDiff != nil {
		diffVal = *cashDiff
	}
	if closedAt != nil {
		closedVal = closedAt.UTC()
	}
	res, err := db.ExecContext(context.Background(), `
		INSERT INTO pos_sessions (
			owner_id, business_id, location_id, staff_id, pos_user_id,
			status, cash_difference, opened_at, closed_at
		) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)`,
		testutil.OwnerID, businessID, locationID, staffID, puVal,
		status, diffVal, openedAt.UTC(), closedVal,
	)
	if err != nil {
		t.Fatalf("insert pos_sessions: %v", err)
	}
	id, err := res.LastInsertId()
	if err != nil {
		t.Fatalf("session id: %v", err)
	}
	return id
}

func insertCloseCountRow(
	t *testing.T,
	db *sql.DB,
	businessID, sessionID int64,
	curr, expected string,
	counted, diff *string,
) {
	t.Helper()
	var countedVal, diffVal any
	if counted != nil {
		countedVal = *counted
	}
	if diff != nil {
		diffVal = *diff
	}
	_, err := db.ExecContext(context.Background(), `
		INSERT INTO pos_session_close_counts (business_id, session_id, currency, expected, counted, difference)
		VALUES (?, ?, ?, ?, ?, ?)`,
		businessID, sessionID, curr, expected, countedVal, diffVal,
	)
	if err != nil {
		t.Fatalf("insert pos_session_close_counts: %v", err)
	}
}

func cleanupDrawerSessions(t *testing.T, db *sql.DB, businessIDs ...int64) {
	t.Helper()
	t.Cleanup(func() {
		bg := context.Background()
		for _, bizID := range businessIDs {
			_, _ = db.ExecContext(bg, `DELETE FROM pos_session_close_counts WHERE business_id = ?`, bizID)
			_, _ = db.ExecContext(bg, `DELETE FROM pos_users WHERE business_id = ?`, bizID)
		}
	})
}

func TestRegisterDrawerDifferencesTwoBusinessTenantIsolation(t *testing.T) {
	db := testutil.OpenDB(t)
	api := NewRegisterAPI(application.NewService(testRepository(db), testDashboardReaders(db)))

	a := seedRegisterInsightsTenant(t, db, "drawer-iso-a", "USD", "UTC")
	b := seedRegisterInsightsTenant(t, db, "drawer-iso-b", "USD", "UTC")
	cleanupDrawerSessions(t, db, a.businessID, b.businessID)

	puBRes, err := db.ExecContext(context.Background(), `
		INSERT INTO pos_users (owner_id, business_id, user_id, location_id, name, role, is_active)
		VALUES (?, ?, 880002, ?, 'Secret Biz B Cashier', 'cashier', 1)`,
		testutil.OwnerID, b.businessID, b.locationID,
	)
	if err != nil {
		t.Fatalf("insert pos_user B: %v", err)
	}
	puBID, _ := puBRes.LastInsertId()

	ts := time.Date(2026, 12, 10, 15, 0, 0, 0, time.UTC)
	sessA := insertDrawerSession(t, db, a.businessID, a.locationID, 0, &puBID, "closed", nil, ts.Add(-time.Hour), &ts)
	insertCloseCountRow(t, db, a.businessID, sessA, "USD", "100.000", strPtr("105.000"), strPtr("5.000"))

	sessB := insertDrawerSession(t, db, b.businessID, b.locationID, 880002, &puBID, "closed", nil, ts.Add(-time.Hour), &ts)
	insertCloseCountRow(t, db, b.businessID, sessB, "USD", "100.000", strPtr("50.000"), strPtr("-50.000"))

	ctxA := registerUserCtx(a.businessID, testutil.OwnerID, "insights:financial:view")
	ctxB := registerUserCtx(b.businessID, testutil.OwnerID, "insights:financial:view")

	repA, err := api.GetDrawerDifferencesReport(ctxA, &insightsregisterv1.GetDrawerDifferencesReportRequest{
		From: strPtr("2026-12-10"), To: strPtr("2026-12-10"),
	})
	if err != nil {
		t.Fatalf("report A: %v", err)
	}
	if repA.GetCountedSessionsCount() != 1 || len(repA.GetTotals()) != 1 || repA.GetTotals()[0].GetOverAmount() != "5.00" || repA.GetTotals()[0].GetShortAmount() != "0.00" {
		t.Fatalf("report A = counted %d totals %+v, want 1 session over 5.00", repA.GetCountedSessionsCount(), repA.GetTotals())
	}
	// Business A must NEVER see Business B's cashier name even if pos_user_id pointed at B's row.
	if len(repA.GetCashiers()) != 1 || !repA.GetCashiers()[0].GetIsUnassigned() || repA.GetCashiers()[0].GetCashierName() != "" {
		t.Fatalf("report A leaked foreign cashier name: %+v", repA.GetCashiers())
	}

	repB, err := api.GetDrawerDifferencesReport(ctxB, &insightsregisterv1.GetDrawerDifferencesReportRequest{
		From: strPtr("2026-12-10"), To: strPtr("2026-12-10"),
	})
	if err != nil {
		t.Fatalf("report B: %v", err)
	}
	if repB.GetCountedSessionsCount() != 1 || len(repB.GetTotals()) != 1 || repB.GetTotals()[0].GetShortAmount() != "50.00" || repB.GetTotals()[0].GetNetAmount() != "-50.00" {
		t.Fatalf("report B = counted %d totals %+v, want 1 session short 50.00", repB.GetCountedSessionsCount(), repB.GetTotals())
	}
	if len(repB.GetCashiers()) != 1 || repB.GetCashiers()[0].GetCashierName() != "Secret Biz B Cashier" {
		t.Fatalf("report B cashiers = %+v, want Secret Biz B Cashier", repB.GetCashiers())
	}

	// Foreign location_id is rejected with 404.
	_, err = api.GetDrawerDifferencesReport(ctxA, &insightsregisterv1.GetDrawerDifferencesReportRequest{
		From: strPtr("2026-12-10"), To: strPtr("2026-12-10"), LocationId: int64Ptr(b.locationID),
	})
	if insightsStatus(err) != http.StatusNotFound {
		t.Fatalf("foreign location_id returned %v (status %d), want 404", err, insightsStatus(err))
	}
}

func TestRegisterDrawerDifferencesOverShortLegacyAndExclusions(t *testing.T) {
	db := testutil.OpenDB(t)
	api := NewRegisterAPI(application.NewService(testRepository(db), testDashboardReaders(db)))

	biz := seedRegisterInsightsTenant(t, db, "drawer-rules", "USD", "UTC")
	cleanupDrawerSessions(t, db, biz.businessID)
	ctx := registerUserCtx(biz.businessID, testutil.OwnerID, "insights:financial:view")

	// Second location in KWD (3 decimals).
	loc2Res, err := db.ExecContext(context.Background(),
		`INSERT INTO pos_locations (owner_id, business_id, name, is_active, timezone, currency) VALUES (?, ?, 'Salmiya Counter', 1, 'UTC', 'KWD')`,
		testutil.OwnerID, biz.businessID,
	)
	if err != nil {
		t.Fatalf("insert location 2: %v", err)
	}
	loc2ID, _ := loc2Res.LastInsertId()

	// Cashier Rania works at both locations (same user_id 881001, two pos_users rows -> merged into one cashier).
	puRania1Res, err := db.ExecContext(context.Background(), `
		INSERT INTO pos_users (owner_id, business_id, user_id, location_id, name, role, is_active)
		VALUES (?, ?, 881001, ?, 'Rania Khoury', 'cashier', 1)`,
		testutil.OwnerID, biz.businessID, biz.locationID,
	)
	if err != nil {
		t.Fatalf("insert rania 1: %v", err)
	}
	puRania1, _ := puRania1Res.LastInsertId()

	puRania2Res, err := db.ExecContext(context.Background(), `
		INSERT INTO pos_users (owner_id, business_id, user_id, location_id, name, role, is_active)
		VALUES (?, ?, 881001, ?, 'Rania Khoury', 'cashier', 1)`,
		testutil.OwnerID, biz.businessID, loc2ID,
	)
	if err != nil {
		t.Fatalf("insert rania 2: %v", err)
	}
	puRania2, _ := puRania2Res.LastInsertId()

	// Cashier Tariq at location 1.
	puTariqRes, err := db.ExecContext(context.Background(), `
		INSERT INTO pos_users (owner_id, business_id, user_id, location_id, name, role, is_active)
		VALUES (?, ?, 881002, ?, 'Tariq Nassar', 'cashier', 1)`,
		testutil.OwnerID, biz.businessID, biz.locationID,
	)
	if err != nil {
		t.Fatalf("insert tariq: %v", err)
	}
	puTariq, _ := puTariqRes.LastInsertId()

	ts := time.Date(2026, 12, 10, 18, 0, 0, 0, time.UTC)

	// 1. Rania session 1: close_counts has USD +10.00 (over) AND LBP counted=NULL (uncounted currency!).
	//    Also set pos_sessions.cash_difference = 999.00 to prove it is NOT double-counted!
	s1 := insertDrawerSession(t, db, biz.businessID, biz.locationID, 881001, &puRania1, "closed", strPtr("999.00"), ts.Add(-3*time.Hour), &ts)
	insertCloseCountRow(t, db, biz.businessID, s1, "USD", "100.000", strPtr("110.000"), strPtr("10.000"))
	insertCloseCountRow(t, db, biz.businessID, s1, "LBP", "500000.000", nil, nil)

	// 2. Rania session 2 at loc 2 (KWD 3dp): KWD -0.375 (short) AND USD -4.50 (short).
	s2 := insertDrawerSession(t, db, biz.businessID, loc2ID, 881001, &puRania2, "closed", nil, ts.Add(-2*time.Hour), &ts)
	insertCloseCountRow(t, db, biz.businessID, s2, "KWD", "10.000", strPtr("9.625"), strPtr("-0.375"))
	insertCloseCountRow(t, db, biz.businessID, s2, "USD", "50.000", strPtr("45.500"), strPtr("-4.500"))

	// 3. Tariq legacy session (NO row in pos_session_close_counts): cash_difference = -2.25 in USD.
	insertDrawerSession(t, db, biz.businessID, biz.locationID, 881002, &puTariq, "closed", strPtr("-2.25"), ts.Add(-4*time.Hour), &ts)

	// 4. Tariq exact close session: KWD +0.000 (exact close).
	s4 := insertDrawerSession(t, db, biz.businessID, loc2ID, 881002, &puTariq, "closed", nil, ts.Add(-time.Hour), &ts)
	insertCloseCountRow(t, db, biz.businessID, s4, "KWD", "5.000", strPtr("5.000"), strPtr("0.000"))

	// 5. Open session (must be EXCLUDED, never treated as 0 difference).
	insertDrawerSession(t, db, biz.businessID, biz.locationID, 881001, &puRania1, "open", nil, ts.Add(-30*time.Minute), nil)

	// 6. Closed session with NO close_counts and NULL cash_difference (must be EXCLUDED).
	insertDrawerSession(t, db, biz.businessID, biz.locationID, 881002, &puTariq, "closed", nil, ts.Add(-2*time.Hour), &ts)

	// 7. Closed session with ONLY an uncounted close_count row (counted IS NULL -> EXCLUDED as uncounted session!).
	s7 := insertDrawerSession(t, db, biz.businessID, biz.locationID, 881002, &puTariq, "closed", strPtr("77.00"), ts.Add(-2*time.Hour), &ts)
	insertCloseCountRow(t, db, biz.businessID, s7, "USD", "20.000", nil, nil)

	rep, err := api.GetDrawerDifferencesReport(ctx, &insightsregisterv1.GetDrawerDifferencesReportRequest{
		From: strPtr("2026-12-10"), To: strPtr("2026-12-10"), Page: int32Ptr(1), Limit: int32Ptr(1),
	})
	if err != nil {
		t.Fatalf("drawer differences report: %v", err)
	}

	// Counted sessions: s1, s2, s3 (legacy), s4 = 4.
	if rep.GetCountedSessionsCount() != 4 {
		t.Fatalf("counted_sessions_count = %d, want 4", rep.GetCountedSessionsCount())
	}
	// Open sessions excluded: 1 (the open session seeded above; initial tenant session was opened at NOW(), outside 2026-12-10).
	if rep.GetOpenSessionsExcluded() != 1 {
		t.Fatalf("open_sessions_excluded = %d, want 1", rep.GetOpenSessionsExcluded())
	}
	// Uncounted closed sessions excluded: s6 + s7 = 2.
	if rep.GetUncountedSessionsExcluded() != 2 {
		t.Fatalf("uncounted_sessions_excluded = %d, want 2", rep.GetUncountedSessionsExcluded())
	}
	// Uncounted currency rows skipped: s1 LBP + s7 USD = 2.
	if rep.GetUncountedCurrencyCountsExcluded() != 2 {
		t.Fatalf("uncounted_currency_counts_excluded = %d, want 2", rep.GetUncountedCurrencyCountsExcluded())
	}

	// Overall totals: KWD (over 0.000, short 0.375, net -0.375, 3dp) and USD (over 10.00, short 6.75, net 3.25).
	// LBP must NOT appear because its only row had counted = NULL!
	totals := map[string]*insightsregisterv1.DrawerCurrencyDifference{}
	for _, tot := range rep.GetTotals() {
		totals[tot.GetCurrency()] = tot
	}
	if len(totals) != 2 {
		t.Fatalf("totals = %+v, want 2 currencies (KWD and USD, no LBP)", rep.GetTotals())
	}
	kwd := totals["KWD"]
	if kwd.GetMinorUnits() != 3 || kwd.GetOverAmount() != "0.000" || kwd.GetShortAmount() != "0.375" || kwd.GetNetAmount() != "-0.375" || kwd.GetShortCount() != 1 || kwd.GetExactCount() != 1 {
		t.Fatalf("KWD total = %+v, want over=0.000 short=0.375 net=-0.375 shortCount=1 exactCount=1", kwd)
	}
	usd := totals["USD"]
	if usd.GetOverAmount() != "10.00" || usd.GetShortAmount() != "6.75" || usd.GetNetAmount() != "3.25" || usd.GetOverCount() != 1 || usd.GetShortCount() != 2 {
		t.Fatalf("USD total = %+v, want over=10.00 short=6.75 net=3.25 overCount=1 shortCount=2", usd)
	}

	// Pagination: 2 total cashiers (Rania merged across both locations, Tariq). Page 1 (limit=1) returns Rania first (3 discrepancies vs Tariq's 1).
	if rep.GetPagination().GetTotal() != 2 || !rep.GetPagination().GetHasNext() || len(rep.GetCashiers()) != 1 {
		t.Fatalf("page 1 pagination = %+v len=%d, want 1 of 2 with has_next=true", rep.GetPagination(), len(rep.GetCashiers()))
	}
	rania := rep.GetCashiers()[0]
	if rania.GetCashierName() != "Rania Khoury" || rania.GetSessionCount() != 2 {
		t.Fatalf("page 1 cashier = %+v, want Rania Khoury with 2 sessions", rania)
	}

	page2, err := api.GetDrawerDifferencesReport(ctx, &insightsregisterv1.GetDrawerDifferencesReportRequest{
		From: strPtr("2026-12-10"), To: strPtr("2026-12-10"), Page: int32Ptr(2), Limit: int32Ptr(1),
	})
	if err != nil {
		t.Fatalf("page 2: %v", err)
	}
	if len(page2.GetCashiers()) != 1 || page2.GetCashiers()[0].GetCashierName() != "Tariq Nassar" || page2.GetPagination().GetHasNext() || !page2.GetPagination().GetHasPrev() {
		t.Fatalf("page 2 = %+v pagination=%+v, want Tariq Nassar", page2.GetCashiers(), page2.GetPagination())
	}

	// Location filter (loc2ID) returns only s2 and s4.
	loc2Rep, err := api.GetDrawerDifferencesReport(ctx, &insightsregisterv1.GetDrawerDifferencesReportRequest{
		From: strPtr("2026-12-10"), To: strPtr("2026-12-10"), LocationId: int64Ptr(loc2ID),
	})
	if err != nil {
		t.Fatalf("loc2 report: %v", err)
	}
	if loc2Rep.GetCountedSessionsCount() != 2 || loc2Rep.GetOpenSessionsExcluded() != 0 || loc2Rep.GetUncountedSessionsExcluded() != 0 {
		t.Fatalf("loc2 report = counted %d open %d uncounted %d, want 2/0/0",
			loc2Rep.GetCountedSessionsCount(), loc2Rep.GetOpenSessionsExcluded(), loc2Rep.GetUncountedSessionsExcluded())
	}
}

func TestRegisterDrawerDifferencesFollowsBusinessBeirutTimezone(t *testing.T) {
	db := testutil.OpenDB(t)
	api := NewRegisterAPI(application.NewService(testRepository(db), testDashboardReaders(db)))

	biz := seedRegisterInsightsTenant(t, db, "drawer-beirut", "USD", "Asia/Beirut")
	cleanupDrawerSessions(t, db, biz.businessID)
	ctx := registerUserCtx(biz.businessID, testutil.OwnerID, "insights:financial:view")

	// 2026-12-11 22:05:00 UTC is 2026-12-12 00:05:00 Asia/Beirut (just after local midnight).
	closedAt := time.Date(2026, 12, 11, 22, 5, 0, 0, time.UTC)
	sessID := insertDrawerSession(t, db, biz.businessID, biz.locationID, testutil.OwnerID, nil, "closed", nil, closedAt.Add(-time.Hour), &closedAt)
	insertCloseCountRow(t, db, biz.businessID, sessID, "USD", "50.000", strPtr("48.000"), strPtr("-2.000"))

	dec11, err := api.GetDrawerDifferencesReport(ctx, &insightsregisterv1.GetDrawerDifferencesReportRequest{
		From: strPtr("2026-12-11"), To: strPtr("2026-12-11"),
	})
	if err != nil {
		t.Fatalf("dec 11: %v", err)
	}
	if dec11.GetCountedSessionsCount() != 0 {
		t.Fatalf("dec 11 counted_sessions_count = %d, want 0 (closed after Beirut midnight)", dec11.GetCountedSessionsCount())
	}

	dec12, err := api.GetDrawerDifferencesReport(ctx, &insightsregisterv1.GetDrawerDifferencesReportRequest{
		From: strPtr("2026-12-12"), To: strPtr("2026-12-12"),
	})
	if err != nil {
		t.Fatalf("dec 12: %v", err)
	}
	if dec12.GetCountedSessionsCount() != 1 || len(dec12.GetTotals()) != 1 || dec12.GetTotals()[0].GetShortAmount() != "2.00" {
		t.Fatalf("dec 12 = counted %d totals %+v, want 1 session short 2.00", dec12.GetCountedSessionsCount(), dec12.GetTotals())
	}
}

func TestRegisterDrawerDifferencesResolvesStaffIDFromBusinessUsers(t *testing.T) {
	db := testutil.OpenDB(t)
	api := NewRegisterAPI(application.NewService(testRepository(db), testDashboardReaders(db)))

	bizA := seedRegisterInsightsTenant(t, db, "drawer-staff-a", "USD", "UTC")
	bizB := seedRegisterInsightsTenant(t, db, "drawer-staff-b", "USD", "UTC")
	cleanupDrawerSessions(t, db, bizA.businessID, bizB.businessID)

	bg := context.Background()
	resA, err := db.ExecContext(bg, `
		INSERT INTO users (business_id, email, password_hash, full_name, onboarded)
		VALUES (?, ?, 'test-hash', 'Layla Mansour', TRUE)`,
		bizA.businessID, fmt.Sprintf("layla-%d@test.local", bizA.businessID),
	)
	if err != nil {
		t.Fatalf("insert bizA user: %v", err)
	}
	userAID, _ := resA.LastInsertId()

	resB, err := db.ExecContext(bg, `
		INSERT INTO users (business_id, email, password_hash, full_name, onboarded)
		VALUES (?, ?, 'test-hash', 'Foreign Biz B Staff', TRUE)`,
		bizB.businessID, fmt.Sprintf("foreign-%d@test.local", bizB.businessID),
	)
	if err != nil {
		t.Fatalf("insert bizB user: %v", err)
	}
	userBID, _ := resB.LastInsertId()

	if _, err := db.ExecContext(bg, `
		INSERT INTO authorization_business_members (business_id, user_id, member_type, status)
		VALUES (?, ?, 'member', 'active'), (?, ?, 'member', 'active')`,
		bizA.businessID, userAID, bizB.businessID, userBID,
	); err != nil {
		t.Fatalf("insert business members: %v", err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(bg, `DELETE FROM authorization_business_members WHERE user_id IN (?, ?)`, userAID, userBID)
		_, _ = db.ExecContext(bg, `DELETE FROM users WHERE id IN (?, ?)`, userAID, userBID)
	})

	ts := time.Date(2026, 12, 10, 16, 0, 0, 0, time.UTC)
	// Production open-session path: pos_user_id is NULL, staff_id holds the user ID.
	sessMember := insertDrawerSession(t, db, bizA.businessID, bizA.locationID, userAID, nil, "closed", nil, ts.Add(-time.Hour), &ts)
	insertCloseCountRow(t, db, bizA.businessID, sessMember, "USD", "100.000", strPtr("104.500"), strPtr("4.500"))

	// Foreign user ID stored in staff_id must never resolve across businesses.
	sessForeign := insertDrawerSession(t, db, bizA.businessID, bizA.locationID, userBID, nil, "closed", nil, ts.Add(-2*time.Hour), &ts)
	insertCloseCountRow(t, db, bizA.businessID, sessForeign, "USD", "80.000", strPtr("78.000"), strPtr("-2.000"))

	ctxA := registerUserCtx(bizA.businessID, testutil.OwnerID, "insights:financial:view")
	rep, err := api.GetDrawerDifferencesReport(ctxA, &insightsregisterv1.GetDrawerDifferencesReportRequest{
		From: strPtr("2026-12-10"), To: strPtr("2026-12-10"),
	})
	if err != nil {
		t.Fatalf("drawer report: %v", err)
	}
	if len(rep.GetCashiers()) != 2 {
		t.Fatalf("cashiers = %+v, want 2", rep.GetCashiers())
	}

	var foundMember, foundUnassigned bool
	for _, c := range rep.GetCashiers() {
		if c.GetCashierName() == "Foreign Biz B Staff" {
			t.Fatalf("cross-tenant staff name leaked: %+v", c)
		}
		if c.GetCashierKey() == fmt.Sprintf("user:%d", userAID) {
			foundMember = true
			if c.GetCashierName() != "Layla Mansour" || c.GetIsUnassigned() {
				t.Fatalf("member cashier = %+v, want Layla Mansour (assigned)", c)
			}
		}
		if c.GetIsUnassigned() {
			foundUnassigned = true
			if c.GetCashierName() != "" {
				t.Fatalf("unassigned cashier should have empty name, got %q", c.GetCashierName())
			}
		}
	}
	if !foundMember || !foundUnassigned {
		t.Fatalf("expected both resolved staff member and unassigned foreign fallback, got %+v", rep.GetCashiers())
	}
}

func TestRegisterPaginationLargePageDoesNotOverflow(t *testing.T) {
	db := testutil.OpenDB(t)
	api := NewRegisterAPI(application.NewService(testRepository(db), testDashboardReaders(db)))

	biz := seedRegisterInsightsTenant(t, db, "drawer-overflow", "USD", "UTC")
	cleanupDrawerSessions(t, db, biz.businessID)
	ctx := registerUserCtx(biz.businessID, testutil.OwnerID, "insights:financial:view")

	ts := time.Date(2026, 12, 10, 12, 0, 0, 0, time.UTC)
	sessID := insertDrawerSession(t, db, biz.businessID, biz.locationID, 0, nil, "closed", nil, ts.Add(-time.Hour), &ts)
	insertCloseCountRow(t, db, biz.businessID, sessID, "USD", "50.000", strPtr("51.000"), strPtr("1.000"))

	maxPage := int32(math.MaxInt32)
	limit := int32(2)

	drawerRep, err := api.GetDrawerDifferencesReport(ctx, &insightsregisterv1.GetDrawerDifferencesReportRequest{
		From: strPtr("2026-12-10"), To: strPtr("2026-12-10"), Page: &maxPage, Limit: &limit,
	})
	if err != nil {
		t.Fatalf("drawer large page err = %v", err)
	}
	if len(drawerRep.GetCashiers()) != 0 || drawerRep.GetPagination().GetTotal() != 1 {
		t.Fatalf("drawer large page = %+v pagination=%+v, want 0 items total 1", drawerRep.GetCashiers(), drawerRep.GetPagination())
	}

	cashOutRep, err := api.GetCashOutReport(ctx, &insightsregisterv1.GetCashOutReportRequest{
		From: strPtr("2026-12-10"), To: strPtr("2026-12-10"), Page: &maxPage, Limit: &limit,
	})
	if err != nil {
		t.Fatalf("cash out large page err = %v", err)
	}
	if len(cashOutRep.GetGroups()) != 0 {
		t.Fatalf("cash out large page groups = %+v, want 0", cashOutRep.GetGroups())
	}
}

func TestRegisterEndpointsEnforceFeatureGate(t *testing.T) {
	db := testutil.OpenDB(t)
	biz := seedRegisterInsightsTenant(t, db, "drawer-flag-gate", "USD", "UTC")
	cleanupDrawerSessions(t, db, biz.businessID)
	ctx := registerUserCtx(biz.businessID, testutil.OwnerID, "insights:financial:view")

	disabledAPI := NewRegisterAPI(application.NewService(testRepository(db), testDashboardReaders(db))).
		WithFeatureGate(func(_ context.Context, _, _ int64) bool { return false })

	if _, err := disabledAPI.ListRegisterLocations(ctx, &insightsregisterv1.ListRegisterLocationsRequest{}); insightsStatus(err) != http.StatusForbidden {
		t.Fatalf("ListRegisterLocations status = %d (err=%v), want 403", insightsStatus(err), err)
	}
	if _, err := disabledAPI.GetCashOutReport(ctx, &insightsregisterv1.GetCashOutReportRequest{}); insightsStatus(err) != http.StatusForbidden {
		t.Fatalf("GetCashOutReport status = %d (err=%v), want 403", insightsStatus(err), err)
	}
	if _, err := disabledAPI.GetDrawerDifferencesReport(ctx, &insightsregisterv1.GetDrawerDifferencesReportRequest{}); insightsStatus(err) != http.StatusForbidden {
		t.Fatalf("GetDrawerDifferencesReport status = %d (err=%v), want 403", insightsStatus(err), err)
	}

	enabledAPI := NewRegisterAPI(application.NewService(testRepository(db), testDashboardReaders(db))).
		WithFeatureGate(func(_ context.Context, businessID, _ int64) bool { return businessID == biz.businessID })
	if _, err := enabledAPI.GetDrawerDifferencesReport(ctx, &insightsregisterv1.GetDrawerDifferencesReportRequest{
		From: strPtr("2026-12-10"), To: strPtr("2026-12-10"),
	}); err != nil {
		t.Fatalf("enabled feature gate err = %v, want nil", err)
	}
}
