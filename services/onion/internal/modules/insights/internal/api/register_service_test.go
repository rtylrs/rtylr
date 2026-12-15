package api

import (
	"context"
	"database/sql"
	"fmt"
	"net/http"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/insights/internal/application"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/testutil"
	insightsregisterv1 "github.com/voxire/voxie/gen/go/insights/register/v1"
)

type registerTestTenant struct {
	businessID int64
	ownerID    int64
	locationID int64
	sessionID  int64
}

func registerUserCtx(businessID, userID int64, permissions ...string) context.Context {
	return authPkg.WithAuthUser(context.Background(), &authPkg.AuthUser{
		BusinessID: businessID,
		UserID:     userID,
		EffectiveAccess: &authorization.EffectiveAccess{
			Apps: []authorization.EffectiveAppAccess{{
				AppID:       authorization.AppInsights,
				Licensed:    true,
				HasAccess:   true,
				Permissions: permissions,
			}},
		},
	})
}

func seedRegisterInsightsTenant(t *testing.T, db *sql.DB, suffix, currency, timezone string) registerTestTenant {
	t.Helper()
	ctx := context.Background()
	unique := fmt.Sprintf("insights-reg-%s-%d", suffix, time.Now().UnixNano())

	res, err := db.ExecContext(ctx,
		`INSERT INTO businesses (name, owner_id, timezone, currency, slug, is_active) VALUES (?, ?, ?, ?, ?, 1)`,
		"Biz "+unique, testutil.OwnerID, timezone, currency, unique,
	)
	if err != nil {
		t.Fatalf("insert business %s: %v", suffix, err)
	}
	bizID, err := res.LastInsertId()
	if err != nil {
		t.Fatalf("business id: %v", err)
	}

	locRes, err := db.ExecContext(ctx,
		`INSERT INTO pos_locations (owner_id, business_id, name, is_active, timezone, currency) VALUES (?, ?, ?, 1, ?, ?)`,
		testutil.OwnerID, bizID, "Branch "+suffix, timezone, currency,
	)
	if err != nil {
		t.Fatalf("insert location %s: %v", suffix, err)
	}
	locID, err := locRes.LastInsertId()
	if err != nil {
		t.Fatalf("location id: %v", err)
	}

	sessRes, err := db.ExecContext(ctx,
		`INSERT INTO pos_sessions (owner_id, business_id, location_id, staff_id, status) VALUES (?, ?, ?, ?, 'open')`,
		testutil.OwnerID, bizID, locID, testutil.OwnerID,
	)
	if err != nil {
		t.Fatalf("insert session %s: %v", suffix, err)
	}
	sessID, err := sessRes.LastInsertId()
	if err != nil {
		t.Fatalf("session id: %v", err)
	}

	t.Cleanup(func() {
		bg := context.Background()
		_, _ = db.ExecContext(bg, `DELETE FROM pos_cash_movements WHERE business_id = ?`, bizID)
		_, _ = db.ExecContext(bg, `DELETE FROM pos_sessions WHERE business_id = ?`, bizID)
		_, _ = db.ExecContext(bg, `DELETE FROM pos_locations WHERE business_id = ?`, bizID)
		_, _ = db.ExecContext(bg, `DELETE FROM erp_suppliers WHERE business_id = ?`, bizID)
		_, _ = db.ExecContext(bg, `DELETE FROM finance_expense_categories WHERE business_id = ?`, bizID)
		_, _ = db.ExecContext(bg, `DELETE FROM businesses WHERE id = ?`, bizID)
	})

	return registerTestTenant{
		businessID: bizID,
		ownerID:    testutil.OwnerID,
		locationID: locID,
		sessionID:  sessID,
	}
}

func insertCashMovementRow(
	t *testing.T,
	db *sql.DB,
	businessID, branchID, sessionID int64,
	movementType, amount, curr string,
	baseAmount *string,
	baseCurr, fromPlace, toPlace string,
	categoryID, supplierID *int64,
	reviewStatus string,
	occurredAt *time.Time,
	createdAt time.Time,
) {
	t.Helper()
	var baseVal any
	if baseAmount != nil {
		baseVal = *baseAmount
	}
	var catVal any
	if categoryID != nil {
		catVal = *categoryID
	}
	var supVal any
	if supplierID != nil {
		supVal = *supplierID
	}
	var occVal any
	if occurredAt != nil {
		occVal = occurredAt.UTC()
	}
	if reviewStatus == "" {
		reviewStatus = "none"
	}
	_, err := db.ExecContext(context.Background(), `
		INSERT INTO pos_cash_movements (
			business_id, branch_id, session_id, employee_id, type, amount, currency,
			base_amount, base_currency, payment_method, from_place, to_place,
			category_id, supplier_id, review_status, occurred_at, created_at
		) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 'cash', ?, ?, ?, ?, ?, ?, ?)`,
		businessID, branchID, sessionID, testutil.OwnerID, movementType, amount, curr,
		baseVal, baseCurr, fromPlace, toPlace,
		catVal, supVal, reviewStatus, occVal, createdAt.UTC(),
	)
	if err != nil {
		t.Fatalf("insert pos_cash_movements (%s): %v", movementType, err)
	}
}

func strPtr(s string) *string { return &s }
func int64Ptr(v int64) *int64 { return &v }
func int32Ptr(v int32) *int32 { return &v }

func TestRegisterCashOutTwoBusinessTenantIsolation(t *testing.T) {
	db := testutil.OpenDB(t)
	api := NewRegisterAPI(application.NewService(testRepository(db), testDashboardReaders(db)))

	a := seedRegisterInsightsTenant(t, db, "iso-a", "USD", "UTC")
	b := seedRegisterInsightsTenant(t, db, "iso-b", "USD", "UTC")

	catBRes, err := db.ExecContext(context.Background(),
		`INSERT INTO finance_expense_categories (owner_id, business_id, name) VALUES (?, ?, 'Secret Biz B Category')`,
		testutil.OwnerID, b.businessID,
	)
	if err != nil {
		t.Fatalf("insert category B: %v", err)
	}
	catBID, _ := catBRes.LastInsertId()

	supBRes, err := db.ExecContext(context.Background(),
		`INSERT INTO erp_suppliers (owner_id, business_id, name, is_active) VALUES (?, ?, 'Secret Biz B Supplier', 1)`,
		testutil.OwnerID, b.businessID,
	)
	if err != nil {
		t.Fatalf("insert supplier B: %v", err)
	}
	supBID, _ := supBRes.LastInsertId()

	ts := time.Date(2026, 12, 10, 12, 0, 0, 0, time.UTC)
	insertCashMovementRow(t, db, a.businessID, a.locationID, a.sessionID,
		"cash_out", "15.500", "USD", strPtr("15.500"), "USD", "drawer", "outside",
		&catBID, &supBID, "pending", &ts, ts)
	insertCashMovementRow(t, db, b.businessID, b.locationID, b.sessionID,
		"cash_out", "999.000", "USD", strPtr("999.000"), "USD", "drawer", "outside",
		&catBID, &supBID, "pending", &ts, ts)

	ctxA := registerUserCtx(a.businessID, testutil.OwnerID, "insights:financial:view")
	ctxB := registerUserCtx(b.businessID, testutil.OwnerID, "insights:financial:view")

	// ListRegisterLocations isolates businesses.
	locsA, err := api.ListRegisterLocations(ctxA, &insightsregisterv1.ListRegisterLocationsRequest{})
	if err != nil {
		t.Fatalf("list locations A: %v", err)
	}
	if len(locsA.GetLocations()) != 1 || locsA.GetLocations()[0].GetId() != a.locationID {
		t.Fatalf("locations A = %+v, want only %d", locsA.GetLocations(), a.locationID)
	}
	locsB, err := api.ListRegisterLocations(ctxB, &insightsregisterv1.ListRegisterLocationsRequest{})
	if err != nil {
		t.Fatalf("list locations B: %v", err)
	}
	if len(locsB.GetLocations()) != 1 || locsB.GetLocations()[0].GetId() != b.locationID {
		t.Fatalf("locations B = %+v, want only %d", locsB.GetLocations(), b.locationID)
	}

	// CashOutReport isolates totals between A and B.
	repA, err := api.GetCashOutReport(ctxA, &insightsregisterv1.GetCashOutReportRequest{
		From: strPtr("2026-12-10"), To: strPtr("2026-12-10"), GroupBy: strPtr("type"),
	})
	if err != nil {
		t.Fatalf("report A: %v", err)
	}
	if repA.GetEntryCount() != 1 || len(repA.GetTotals()) != 1 || repA.GetTotals()[0].GetAmount() != "15.50" {
		t.Fatalf("report A = count %d totals %+v, want 1 entry of 15.50", repA.GetEntryCount(), repA.GetTotals())
	}

	repB, err := api.GetCashOutReport(ctxB, &insightsregisterv1.GetCashOutReportRequest{
		From: strPtr("2026-12-10"), To: strPtr("2026-12-10"), GroupBy: strPtr("type"),
	})
	if err != nil {
		t.Fatalf("report B: %v", err)
	}
	if repB.GetEntryCount() != 1 || len(repB.GetTotals()) != 1 || repB.GetTotals()[0].GetAmount() != "999.00" {
		t.Fatalf("report B = count %d totals %+v, want 1 entry of 999.00", repB.GetEntryCount(), repB.GetTotals())
	}

	// Passing another business's location_id is rejected with 404.
	_, err = api.GetCashOutReport(ctxA, &insightsregisterv1.GetCashOutReportRequest{
		From: strPtr("2026-12-10"), To: strPtr("2026-12-10"), LocationId: int64Ptr(b.locationID),
	})
	if insightsStatus(err) != http.StatusNotFound {
		t.Fatalf("foreign location_id returned %v (status %d), want 404", err, insightsStatus(err))
	}

	// Business A must never resolve Business B's supplier or category names.
	for _, groupBy := range []string{"category", "supplier"} {
		rep, err := api.GetCashOutReport(ctxA, &insightsregisterv1.GetCashOutReportRequest{
			From: strPtr("2026-12-10"), To: strPtr("2026-12-10"), GroupBy: strPtr(groupBy),
		})
		if err != nil {
			t.Fatalf("report A group %s: %v", groupBy, err)
		}
		if len(rep.GetGroups()) != 1 || !rep.GetGroups()[0].GetIsUnassigned() || rep.GetGroups()[0].GetLabel() != "" {
			t.Fatalf("group %s leaked foreign name: %+v", groupBy, rep.GetGroups())
		}
	}
}

func TestRegisterCashOutRulesCurrenciesUnknownTypesAndGroupings(t *testing.T) {
	db := testutil.OpenDB(t)
	api := NewRegisterAPI(application.NewService(testRepository(db), testDashboardReaders(db)))

	biz := seedRegisterInsightsTenant(t, db, "rules", "USD", "UTC")
	ctx := registerUserCtx(biz.businessID, testutil.OwnerID, "insights:financial:view")

	// Second location for location filtering & grouping.
	loc2Res, err := db.ExecContext(context.Background(),
		`INSERT INTO pos_locations (owner_id, business_id, name, is_active, timezone, currency) VALUES (?, ?, 'Hamra Branch', 1, 'UTC', 'KWD')`,
		testutil.OwnerID, biz.businessID,
	)
	if err != nil {
		t.Fatalf("insert location 2: %v", err)
	}
	loc2ID, _ := loc2Res.LastInsertId()

	catRes, err := db.ExecContext(context.Background(),
		`INSERT INTO finance_expense_categories (owner_id, business_id, name) VALUES (?, ?, 'Supplies')`,
		testutil.OwnerID, biz.businessID,
	)
	if err != nil {
		t.Fatalf("insert category: %v", err)
	}
	catID, _ := catRes.LastInsertId()

	supRes, err := db.ExecContext(context.Background(),
		`INSERT INTO erp_suppliers (owner_id, business_id, name, is_active) VALUES (?, ?, 'Cedar Roasters', 1)`,
		testutil.OwnerID, biz.businessID,
	)
	if err != nil {
		t.Fatalf("insert supplier: %v", err)
	}
	supID, _ := supRes.LastInsertId()

	ts := time.Date(2026, 12, 10, 14, 0, 0, 0, time.UTC)

	// Included cash-out entries:
	// 1. Standard USD cash_out with base_amount, category, supplier.
	insertCashMovementRow(t, db, biz.businessID, biz.locationID, biz.sessionID,
		"cash_out", "25.500", "USD", strPtr("25.500"), "USD", "drawer", "outside",
		&catID, &supID, "pending", &ts, ts)
	// 2. KWD cash_out with 3 decimals (1.250 + 0.375 = 1.625) and stored base_amount.
	insertCashMovementRow(t, db, biz.businessID, loc2ID, biz.sessionID,
		"cash_out", "1.250", "KWD", strPtr("4.060"), "USD", "drawer", "outside",
		&catID, nil, "approved", &ts, ts)
	// 3. Unknown future outflow type ("supplier_payout") in KWD with NO base_amount and NO category/supplier.
	insertCashMovementRow(t, db, biz.businessID, loc2ID, biz.sessionID,
		"supplier_payout", "0.375", "KWD", nil, "", "drawer", "outside",
		nil, nil, "pending", &ts, ts)
	// 4. LBP cash_out with NO base_amount and branch_id = 0 (no location).
	insertCashMovementRow(t, db, biz.businessID, 0, biz.sessionID,
		"cash_out", "895000.000", "LBP", nil, "", "drawer", "outside",
		nil, &supID, "none", &ts, ts)

	// Excluded non-cash-out entries (must NEVER appear):
	insertCashMovementRow(t, db, biz.businessID, biz.locationID, biz.sessionID,
		"drop", "100.000", "USD", strPtr("100.000"), "USD", "drawer", "safe", nil, nil, "none", &ts, ts)
	insertCashMovementRow(t, db, biz.businessID, biz.locationID, biz.sessionID,
		"cash_in", "50.000", "USD", strPtr("50.000"), "USD", "outside", "drawer", nil, nil, "none", &ts, ts)
	insertCashMovementRow(t, db, biz.businessID, biz.locationID, biz.sessionID,
		"swap_out", "40.000", "USD", strPtr("40.000"), "USD", "drawer", "exchange", nil, nil, "none", &ts, ts)
	insertCashMovementRow(t, db, biz.businessID, biz.locationID, biz.sessionID,
		"swap_in", "3580000.000", "LBP", strPtr("40.000"), "USD", "exchange", "drawer", nil, nil, "none", &ts, ts)
	insertCashMovementRow(t, db, biz.businessID, biz.locationID, biz.sessionID,
		"customer_payment", "30.000", "USD", strPtr("30.000"), "USD", "outside", "outside", nil, nil, "none", &ts, ts)
	insertCashMovementRow(t, db, biz.businessID, biz.locationID, biz.sessionID,
		"customer_deposit", "20.000", "USD", strPtr("20.000"), "USD", "outside", "drawer", nil, nil, "none", &ts, ts)
	insertCashMovementRow(t, db, biz.businessID, biz.locationID, biz.sessionID,
		"driver_hand_in", "70.000", "USD", strPtr("70.000"), "USD", "outside", "drawer", nil, nil, "none", &ts, ts)
	insertCashMovementRow(t, db, biz.businessID, biz.locationID, biz.sessionID,
		"cash_out", "12.000", "USD", strPtr("12.000"), "USD", "drawer", "outside", nil, nil, "voided", &ts, ts)

	// Group by type: checks currencies kept separate, 3 decimals for KWD, base_totals, missing_base_amount_count, unknown type preserved.
	byType, err := api.GetCashOutReport(ctx, &insightsregisterv1.GetCashOutReportRequest{
		From: strPtr("2026-12-10"), To: strPtr("2026-12-10"), GroupBy: strPtr("type"),
	})
	if err != nil {
		t.Fatalf("group by type: %v", err)
	}
	if byType.GetEntryCount() != 4 {
		t.Fatalf("entry_count = %d, want 4", byType.GetEntryCount())
	}
	if byType.GetMissingBaseAmountCount() != 2 {
		t.Fatalf("missing_base_amount_count = %d, want 2", byType.GetMissingBaseAmountCount())
	}

	// Currencies must be separate and exact: KWD=1.625 (3dp), LBP=895000.00 (2dp), USD=25.50 (2dp).
	totals := map[string]*insightsregisterv1.CurrencyAmount{}
	for _, tot := range byType.GetTotals() {
		totals[tot.GetCurrency()] = tot
	}
	if len(totals) != 3 {
		t.Fatalf("totals = %+v, want 3 separate currencies", byType.GetTotals())
	}
	if totals["KWD"].GetAmount() != "1.625" || totals["KWD"].GetMinorUnits() != 3 {
		t.Fatalf("KWD total = %+v, want 1.625 with 3 minor_units", totals["KWD"])
	}
	if totals["USD"].GetAmount() != "25.50" || totals["USD"].GetMinorUnits() != 2 {
		t.Fatalf("USD total = %+v, want 25.50 with 2 minor_units", totals["USD"])
	}
	if totals["LBP"].GetAmount() != "895000.00" {
		t.Fatalf("LBP total = %+v, want 895000.00", totals["LBP"])
	}

	// Stored base_totals: 25.50 + 4.06 = 29.56 USD (the 2 entries with NULL base_amount are NOT recalculated).
	if len(byType.GetBaseTotals()) != 1 || byType.GetBaseTotals()[0].GetCurrency() != "USD" || byType.GetBaseTotals()[0].GetAmount() != "29.56" {
		t.Fatalf("base_totals = %+v, want 29.56 USD", byType.GetBaseTotals())
	}

	// Unknown future type "supplier_payout" must appear as its own group.
	foundUnknown := false
	for _, g := range byType.GetGroups() {
		if g.GetKey() == "supplier_payout" {
			foundUnknown = true
			if g.GetEntryCount() != 1 || len(g.GetTotals()) != 1 || g.GetTotals()[0].GetAmount() != "0.375" || g.GetTotals()[0].GetCurrency() != "KWD" {
				t.Fatalf("unknown type group = %+v, want 1 KWD 0.375", g)
			}
			if g.GetMissingBaseAmountCount() != 1 {
				t.Fatalf("unknown type missing_base_amount_count = %d, want 1", g.GetMissingBaseAmountCount())
			}
		}
	}
	if !foundUnknown {
		t.Fatalf("unknown type supplier_payout missing from groups: %+v", byType.GetGroups())
	}

	// Group by category: Supplies (2 entries) + unassigned (2 entries).
	byCategory, err := api.GetCashOutReport(ctx, &insightsregisterv1.GetCashOutReportRequest{
		From: strPtr("2026-12-10"), To: strPtr("2026-12-10"), GroupBy: strPtr("category"),
	})
	if err != nil {
		t.Fatalf("group by category: %v", err)
	}
	if len(byCategory.GetGroups()) != 2 {
		t.Fatalf("category groups = %d, want 2", len(byCategory.GetGroups()))
	}
	var sawSupplies, sawNoCategory bool
	for _, g := range byCategory.GetGroups() {
		if g.GetLabel() == "Supplies" && !g.GetIsUnassigned() && g.GetEntryCount() == 2 {
			sawSupplies = true
		}
		if g.GetIsUnassigned() && g.GetEntryCount() == 2 {
			sawNoCategory = true
		}
	}
	if !sawSupplies || !sawNoCategory {
		t.Fatalf("category groups = %+v, want Supplies (2) and unassigned (2)", byCategory.GetGroups())
	}

	// Group by supplier: Cedar Roasters (2 entries) + unassigned (2 entries).
	bySupplier, err := api.GetCashOutReport(ctx, &insightsregisterv1.GetCashOutReportRequest{
		From: strPtr("2026-12-10"), To: strPtr("2026-12-10"), GroupBy: strPtr("supplier"),
	})
	if err != nil {
		t.Fatalf("group by supplier: %v", err)
	}
	if len(bySupplier.GetGroups()) != 2 {
		t.Fatalf("supplier groups = %d, want 2", len(bySupplier.GetGroups()))
	}

	// Group by location with pagination (limit=2, 3 total groups: Branch rules, Hamra Branch, No location).
	page1, err := api.GetCashOutReport(ctx, &insightsregisterv1.GetCashOutReportRequest{
		From: strPtr("2026-12-10"), To: strPtr("2026-12-10"), GroupBy: strPtr("location"),
		Page: int32Ptr(1), Limit: int32Ptr(2),
	})
	if err != nil {
		t.Fatalf("group by location page 1: %v", err)
	}
	if len(page1.GetGroups()) != 2 || page1.GetPagination().GetTotal() != 3 || !page1.GetPagination().GetHasNext() || page1.GetPagination().GetHasPrev() {
		t.Fatalf("location page 1 = len %d pagination %+v, want 2 of 3 with has_next=true", len(page1.GetGroups()), page1.GetPagination())
	}
	page2, err := api.GetCashOutReport(ctx, &insightsregisterv1.GetCashOutReportRequest{
		From: strPtr("2026-12-10"), To: strPtr("2026-12-10"), GroupBy: strPtr("location"),
		Page: int32Ptr(2), Limit: int32Ptr(2),
	})
	if err != nil {
		t.Fatalf("group by location page 2: %v", err)
	}
	if len(page2.GetGroups()) != 1 || page2.GetPagination().GetHasNext() || !page2.GetPagination().GetHasPrev() {
		t.Fatalf("location page 2 = len %d pagination %+v, want 1 of 3 with has_prev=true", len(page2.GetGroups()), page2.GetPagination())
	}

	// Filter by loc2ID returns only the 2 KWD entries at Hamra Branch.
	filtered, err := api.GetCashOutReport(ctx, &insightsregisterv1.GetCashOutReportRequest{
		From: strPtr("2026-12-10"), To: strPtr("2026-12-10"), LocationId: int64Ptr(loc2ID), GroupBy: strPtr("type"),
	})
	if err != nil {
		t.Fatalf("filtered by location: %v", err)
	}
	if filtered.GetEntryCount() != 2 || len(filtered.GetTotals()) != 1 || filtered.GetTotals()[0].GetCurrency() != "KWD" || filtered.GetTotals()[0].GetAmount() != "1.625" {
		t.Fatalf("location-filtered report = count %d totals %+v, want 2 entries of 1.625 KWD", filtered.GetEntryCount(), filtered.GetTotals())
	}
}

func TestRegisterCashOutFollowsBusinessBeirutTimezone(t *testing.T) {
	db := testutil.OpenDB(t)
	api := NewRegisterAPI(application.NewService(testRepository(db), testDashboardReaders(db)))

	// Asia/Beirut is UTC+2 in December.
	biz := seedRegisterInsightsTenant(t, db, "beirut", "USD", "Asia/Beirut")
	ctx := registerUserCtx(biz.businessID, testutil.OwnerID, "insights:financial:view")

	// 2026-12-11 22:05:00 UTC is 2026-12-12 00:05:00 Asia/Beirut (5 minutes after local midnight).
	justAfterBeirutMidnight := time.Date(2026, 12, 11, 22, 5, 0, 0, time.UTC)
	insertCashMovementRow(t, db, biz.businessID, biz.locationID, biz.sessionID,
		"cash_out", "18.000", "USD", strPtr("18.000"), "USD", "drawer", "outside",
		nil, nil, "pending", &justAfterBeirutMidnight, justAfterBeirutMidnight)

	// Dec 11 in Beirut ends at 2026-12-11 22:00:00 UTC, so the entry must NOT be on Dec 11.
	dec11, err := api.GetCashOutReport(ctx, &insightsregisterv1.GetCashOutReportRequest{
		From: strPtr("2026-12-11"), To: strPtr("2026-12-11"),
	})
	if err != nil {
		t.Fatalf("dec 11 report: %v", err)
	}
	if dec11.GetTimezone() != "Asia/Beirut" {
		t.Fatalf("timezone = %q, want Asia/Beirut", dec11.GetTimezone())
	}
	if dec11.GetEntryCount() != 0 {
		t.Fatalf("dec 11 entry_count = %d, want 0 (entry occurred after Beirut midnight)", dec11.GetEntryCount())
	}

	// Dec 12 in Beirut starts at 2026-12-11 22:00:00 UTC, so the entry MUST land on Dec 12.
	dec12, err := api.GetCashOutReport(ctx, &insightsregisterv1.GetCashOutReportRequest{
		From: strPtr("2026-12-12"), To: strPtr("2026-12-12"),
	})
	if err != nil {
		t.Fatalf("dec 12 report: %v", err)
	}
	if dec12.GetEntryCount() != 1 || len(dec12.GetTotals()) != 1 || dec12.GetTotals()[0].GetAmount() != "18.00" {
		t.Fatalf("dec 12 report = count %d totals %+v, want 1 entry of 18.00 USD", dec12.GetEntryCount(), dec12.GetTotals())
	}
}

func TestRegisterCashOutRejectsInvalidParameters(t *testing.T) {
	db := testutil.OpenDB(t)
	api := NewRegisterAPI(application.NewService(testRepository(db), testDashboardReaders(db)))
	biz := seedRegisterInsightsTenant(t, db, "invalid", "USD", "UTC")
	ctx := registerUserCtx(biz.businessID, testutil.OwnerID, "insights:financial:view")

	if _, err := api.GetCashOutReport(ctx, &insightsregisterv1.GetCashOutReportRequest{
		GroupBy: strPtr("invalid"),
	}); insightsStatus(err) != http.StatusBadRequest {
		t.Fatalf("invalid group_by returned %v, want 400", err)
	}

	if _, err := api.GetCashOutReport(ctx, &insightsregisterv1.GetCashOutReportRequest{
		LocationId: int64Ptr(-1),
	}); insightsStatus(err) != http.StatusBadRequest {
		t.Fatalf("negative location_id returned %v, want 400", err)
	}

	if _, err := api.GetCashOutReport(ctx, &insightsregisterv1.GetCashOutReportRequest{
		From: strPtr("2026-12-15"), To: strPtr("2026-12-10"),
	}); insightsStatus(err) != http.StatusBadRequest {
		t.Fatalf("inverted date range returned %v, want 400", err)
	}

	if _, err := api.GetCashOutReport(ctx, &insightsregisterv1.GetCashOutReportRequest{
		From: strPtr("2026-02-30"), To: strPtr("2026-03-01"),
	}); insightsStatus(err) != http.StatusBadRequest {
		t.Fatalf("invalid calendar date returned %v, want 400", err)
	}

	// User with only dashboard permission is denied on Register endpoints.
	dashCtx := registerUserCtx(biz.businessID, testutil.OwnerID, "insights:dashboard:view")
	if _, err := api.GetCashOutReport(dashCtx, &insightsregisterv1.GetCashOutReportRequest{}); insightsStatus(err) != http.StatusForbidden {
		t.Fatalf("dashboard-only user got %v, want 403", err)
	}
	if _, err := api.ListRegisterLocations(dashCtx, &insightsregisterv1.ListRegisterLocationsRequest{}); insightsStatus(err) != http.StatusForbidden {
		t.Fatalf("dashboard-only user listing locations got %v, want 403", err)
	}
}

func TestRegisterCashOutPositiveDirectionAndLegacyNullOccurredAt(t *testing.T) {
	db := testutil.OpenDB(t)
	api := NewRegisterAPI(application.NewService(testRepository(db), testDashboardReaders(db)))
	biz := seedRegisterInsightsTenant(t, db, "pos-dir", "USD", "UTC")
	ctx := registerUserCtx(biz.businessID, testutil.OwnerID, "insights:financial:view")

	ts := time.Date(2026, 12, 10, 11, 0, 0, 0, time.UTC)

	// 1. Legacy cash_out with occurred_at = NULL (falls back to created_at) and blank to_place -> MUST be included.
	insertCashMovementRow(t, db, biz.businessID, biz.locationID, biz.sessionID,
		"cash_out", "14.250", "USD", strPtr("14.250"), "USD", "", "", nil, nil, "none", nil, ts)
	// 2. Future unknown outflow type with to_place = 'outside' -> MUST be included.
	insertCashMovementRow(t, db, biz.businessID, biz.locationID, biz.sessionID,
		"courier_payout", "5.750", "USD", strPtr("5.750"), "USD", "drawer", "outside", nil, nil, "pending", &ts, ts)
	// 3. Future non-outflow movement to a newly named internal place ('vault') -> MUST NOT be counted as cash out.
	insertCashMovementRow(t, db, biz.businessID, biz.locationID, biz.sessionID,
		"vault_transfer", "250.000", "USD", strPtr("250.000"), "USD", "drawer", "vault", nil, nil, "none", &ts, ts)
	// 4. Future non-cash-out row with blank to_place -> MUST NOT be counted as cash out.
	insertCashMovementRow(t, db, biz.businessID, biz.locationID, biz.sessionID,
		"internal_memo", "99.000", "USD", strPtr("99.000"), "USD", "", "", nil, nil, "none", &ts, ts)

	rep, err := api.GetCashOutReport(ctx, &insightsregisterv1.GetCashOutReportRequest{
		From: strPtr("2026-12-10"), To: strPtr("2026-12-10"), GroupBy: strPtr("type"),
	})
	if err != nil {
		t.Fatalf("cash out report: %v", err)
	}
	if rep.GetEntryCount() != 2 || len(rep.GetTotals()) != 1 || rep.GetTotals()[0].GetAmount() != "20.00" {
		t.Fatalf("report = count %d totals %+v, want 2 entries totaling USD 20.00", rep.GetEntryCount(), rep.GetTotals())
	}
}
