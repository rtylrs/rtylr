package api

import (
	"context"
	"errors"
	"fmt"
	"net/http"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/pos/sessions/internal/application"
	"github.com/voxire/onion/internal/modules/pos/sessions/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/platform/poshistory"
	"github.com/voxire/onion/internal/testutil"
	possessionv1 "github.com/voxire/voxie/gen/go/pos/session/v1"
)

func closeStatus(err error) int {
	if err == nil {
		return http.StatusOK
	}
	var apiErr *onekiterrors.Error
	if errors.As(err, &apiErr) {
		return int(apiErr.GetStatusCode())
	}
	return 0
}

// A drawer that holds dollars, lira and dinars closes with a count per
// currency. Each currency's expected, counted and difference come back, and
// each gets its own History line. Another business cannot close the session,
// a retried close returns what was first stored, and a count for a currency
// the drawer does not hold is refused.
func TestCloseSession_CountsEachCurrency(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	suffix := time.Now().UnixNano()
	businessA, businessB := testutil.OwnerID, int64(991215)

	owner := func(businessID int64) int64 {
		t.Helper()
		created, err := db.ExecContext(ctx, `INSERT IGNORE INTO businesses (id, name, owner_id, currency, is_active) VALUES (?, ?, ?, 'USD', TRUE)`,
			businessID, fmt.Sprintf("Close Test %d", businessID), businessID)
		if err != nil {
			t.Fatal(err)
		}
		if n, _ := created.RowsAffected(); n == 1 {
			t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM businesses WHERE id = ?`, businessID) })
		}
		res, err := db.ExecContext(ctx, `INSERT INTO users (full_name, email, password_hash, business_id) VALUES (?, ?, 'hash', ?)`,
			"Close Owner", fmt.Sprintf("close-owner-%d-%d@example.test", businessID, suffix), businessID)
		if err != nil {
			t.Fatal(err)
		}
		id, _ := res.LastInsertId()
		if _, err := db.ExecContext(ctx,
			`INSERT INTO authorization_business_members (business_id, user_id, member_type, status) VALUES (?, ?, 'admin', 'active')`,
			businessID, id); err != nil {
			t.Fatal(err)
		}
		t.Cleanup(func() {
			_, _ = db.ExecContext(ctx, `DELETE FROM authorization_business_members WHERE business_id = ? AND user_id = ?`, businessID, id)
			_, _ = db.ExecContext(ctx, `DELETE FROM users WHERE id = ?`, id)
		})
		return id
	}
	userA, userB := owner(businessA), owner(businessB)

	res, err := db.ExecContext(ctx, `INSERT INTO pos_locations (owner_id, business_id, name, currency, is_active) VALUES (?, ?, ?, 'USD', TRUE)`,
		businessA, businessA, fmt.Sprintf("Close branch %d", suffix))
	if err != nil {
		t.Fatal(err)
	}
	location, _ := res.LastInsertId()
	res, err = db.ExecContext(ctx, `INSERT INTO pos_sessions (owner_id, business_id, location_id, staff_id, status, opening_cash) VALUES (?, ?, ?, ?, 'open', 100.00)`,
		businessA, businessA, location, userA)
	if err != nil {
		t.Fatal(err)
	}
	session, _ := res.LastInsertId()
	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, `DELETE FROM pos_session_close_counts WHERE session_id = ?`, session)
		_, _ = db.ExecContext(ctx, `DELETE FROM pos_cash_movements WHERE session_id = ?`, session)
		_, _ = db.ExecContext(ctx, `DELETE FROM pos_sessions WHERE id = ?`, session)
		_, _ = db.ExecContext(ctx, `DELETE FROM pos_locations WHERE id = ?`, location)
	})
	for _, leg := range []struct {
		key, kind, amount, code, from, to string
	}{
		{"close-lbp", "swap_out", "10.000", "USD", "drawer", "exchange"},
		{"close-lbp", "swap_in", "895000.000", "LBP", "exchange", "drawer"},
		{"close-kwd", "swap_out", "10.000", "USD", "drawer", "exchange"},
		{"close-kwd", "swap_in", "3.075", "KWD", "exchange", "drawer"},
	} {
		fromID, toID := any(nil), any(nil)
		if leg.from == "drawer" {
			fromID = session
		} else {
			toID = session
		}
		if _, err := db.ExecContext(ctx, `INSERT INTO pos_cash_movements (business_id, branch_id, session_id, employee_id, swap_key, type, amount,
			currency, from_place, from_place_id, to_place, to_place_id) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
			businessA, location, session, userA, fmt.Sprintf("%s-%d", leg.key, suffix), leg.kind, leg.amount, leg.code, leg.from, fromID, leg.to, toID); err != nil {
			t.Fatal(err)
		}
	}

	caller := func(userID, businessID int64) context.Context {
		return auth.WithAuthUser(ctx, &auth.AuthUser{
			UserID: userID, BusinessID: businessID,
			EffectiveAccess: &authorization.EffectiveAccess{
				IsOwner: true,
				Apps:    []authorization.EffectiveAppAccess{{AppID: authorization.AppPOS, Licensed: true, HasAccess: true}},
			},
		})
	}
	history := &memoryHistory{}
	sessionAPI := NewSessionAPI(application.NewService(ctx, infrastructure.NewRepository(db, usdBase)).WithHistory(history))
	float := func(v float64) *float64 { return &v }
	req := &possessionv1.CloseSessionRequest{
		Id:           session,
		ClosingFloat: float(79.5),
		Counts: []*possessionv1.CurrencyCount{
			{Currency: "LBP", Counted: 890000},
			{Currency: "KWD", Counted: 3.075},
		},
	}

	stolen, err := sessionAPI.CloseSession(caller(userB, businessB), req)
	if closeStatus(err) != http.StatusNotFound {
		t.Fatalf("business B closing A's session: %+v, %v", stolen, err)
	}
	var status string
	if err := db.QueryRowContext(ctx, `SELECT status FROM pos_sessions WHERE id = ?`, session).Scan(&status); err != nil || status != "open" {
		t.Fatalf("A's session after B's attempt: %s (%v), want open", status, err)
	}

	eur := &possessionv1.CloseSessionRequest{Id: session, ClosingFloat: float(80), Counts: []*possessionv1.CurrencyCount{{Currency: "EUR", Counted: 5}}}
	if _, err := sessionAPI.CloseSession(caller(userA, businessA), eur); closeStatus(err) != http.StatusBadRequest {
		t.Fatalf("a count for a currency the drawer does not hold: %v, want 400", err)
	}

	closed, err := sessionAPI.CloseSession(caller(userA, businessA), req)
	if err != nil {
		t.Fatalf("close: %v", err)
	}
	want := []struct {
		code                         string
		expected, counted, different float64
	}{
		{"USD", 80, 79.5, -0.5},
		{"KWD", 3.075, 3.075, 0},
		{"LBP", 895000, 890000, -5000},
	}
	if len(closed.GetCounts()) != len(want) {
		t.Fatalf("counts %+v", closed.GetCounts())
	}
	for i, w := range want {
		c := closed.GetCounts()[i]
		if c.GetCurrency() != w.code || c.GetExpected() != w.expected || c.GetCounted() != w.counted || c.GetDifference() != w.different {
			t.Fatalf("count %d = %+v, want %+v", i, c, w)
		}
	}
	lines := history.byAction(poshistory.ActionSessionCloseCounted)
	if len(lines) != 3 {
		t.Fatalf("history lines %d, want one per currency", len(lines))
	}
	for i, line := range lines {
		if line.BusinessID != businessA || line.BranchID != location || line.SessionID == nil || *line.SessionID != session ||
			line.Key != fmt.Sprintf("session.close.counted:%d:%s", session, want[i].code) {
			t.Fatalf("line %d = %+v", i, line)
		}
	}

	again, err := sessionAPI.CloseSession(caller(userA, businessA), &possessionv1.CloseSessionRequest{Id: session, ClosingFloat: float(1)})
	if err != nil {
		t.Fatalf("retried close: %v", err)
	}
	if len(again.GetCounts()) != 3 || again.GetCounts()[0].GetCounted() != 79.5 {
		t.Fatalf("retried close returned %+v, want the counts first stored", again.GetCounts())
	}
	if n := len(history.byAction(poshistory.ActionSessionCloseCounted)); n != 3 {
		t.Fatalf("history lines after retry %d, want 3", n)
	}
	replay, err := sessionAPI.CloseSession(caller(userB, businessB), &possessionv1.CloseSessionRequest{Id: session, ClosingFloat: float(1)})
	if closeStatus(err) != http.StatusNotFound {
		t.Fatalf("business B replaying A's close: %+v, %v", replay, err)
	}
}
