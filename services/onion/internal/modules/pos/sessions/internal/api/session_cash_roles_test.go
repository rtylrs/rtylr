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
	"github.com/voxire/onion/internal/testutil"
	possessionv1 "github.com/voxire/voxie/gen/go/pos/session/v1"
)

// GetSessionCash answers like closing does: whoever may ring up sales reads
// the drawer of the session they opened, and nobody reads another person's.
// Owner and admin pass the permission check by role; a member needs the
// cashier permission.
func TestGetSessionCash_Roles(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	businessID := testutil.OwnerID
	suffix := time.Now().UnixNano()

	newMember := func(kind string) int64 {
		t.Helper()
		res, err := db.ExecContext(ctx,
			`INSERT INTO users (full_name, email, password_hash, business_id) VALUES (?, ?, 'hash', ?)`,
			"Session Cash "+kind, fmt.Sprintf("session-cash-%s-%d@example.test", kind, suffix), businessID)
		if err != nil {
			t.Fatalf("insert %s: %v", kind, err)
		}
		id, _ := res.LastInsertId()
		// Ownership is on the business, not the membership row, whose type is
		// only member or admin; the owner flag is carried by the caller below.
		memberType := "member"
		if kind == "admin" {
			memberType = "admin"
		}
		if _, err := db.ExecContext(ctx,
			`INSERT INTO authorization_business_members (business_id, user_id, member_type, status) VALUES (?, ?, ?, 'active')`,
			businessID, id, memberType); err != nil {
			t.Fatalf("insert membership %s: %v", kind, err)
		}
		res, err = db.ExecContext(ctx,
			`INSERT INTO pos_sessions (owner_id, business_id, staff_id, status, opening_cash) VALUES (?, ?, ?, 'open', 40.00)`,
			businessID, businessID, id)
		if err != nil {
			t.Fatalf("open session for %s: %v", kind, err)
		}
		sessionID, _ := res.LastInsertId()
		if _, err := db.ExecContext(ctx,
			`INSERT INTO pos_orders (owner_id, business_id, session_id, order_number, payment_method, payment_status, status, total, amount_paid, paid_at)
			 VALUES (?, ?, ?, ?, 'cash', 'paid', 'paid', 12.50, 12.50, NOW())`,
			businessID, businessID, sessionID, fmt.Sprintf("SC-%s-%d", kind, suffix)); err != nil {
			t.Fatalf("insert sale for %s: %v", kind, err)
		}
		t.Cleanup(func() {
			_, _ = db.ExecContext(ctx, `DELETE FROM pos_orders WHERE session_id = ?`, sessionID)
			_, _ = db.ExecContext(ctx, `DELETE FROM pos_sessions WHERE id = ?`, sessionID)
			_, _ = db.ExecContext(ctx, `DELETE FROM authorization_business_members WHERE business_id = ? AND user_id = ?`, businessID, id)
			_, _ = db.ExecContext(ctx, `DELETE FROM users WHERE id = ?`, id)
		})
		return id
	}
	sessionOf := func(userID int64) int64 {
		t.Helper()
		var id int64
		if err := db.QueryRowContext(ctx, `SELECT id FROM pos_sessions WHERE staff_id = ? AND business_id = ?`, userID, businessID).Scan(&id); err != nil {
			t.Fatalf("find session: %v", err)
		}
		return id
	}
	cashierScopes := map[string][]authorization.Scope{
		"pos:orders:create": {{Type: "pos_location", ID: "3001"}},
	}
	caller := func(userID int64, owner, admin bool, scopes map[string][]authorization.Scope, permissions ...string) context.Context {
		return auth.WithAuthUser(ctx, &auth.AuthUser{
			UserID:     userID,
			BusinessID: businessID,
			EffectiveAccess: &authorization.EffectiveAccess{
				IsOwner: owner,
				IsAdmin: admin,
				Apps: []authorization.EffectiveAppAccess{{
					AppID: authorization.AppPOS, Licensed: true, HasAccess: true,
					Permissions: permissions, PermissionScopes: scopes,
				}},
			},
		})
	}

	owner := newMember("owner")
	admin := newMember("admin")
	cashier := newMember("cashier")
	noRole := newMember("norole")
	sessionAPI := NewSessionAPI(application.NewService(ctx, infrastructure.NewRepository(db, usdBase)).WithHistory(&memoryHistory{}))

	read := func(callCtx context.Context, sessionID int64) (*possessionv1.GetSessionCashResponse, int) {
		res, err := sessionAPI.GetSessionCash(callCtx, &possessionv1.GetSessionCashRequest{Id: sessionID})
		if err == nil {
			return res, http.StatusOK
		}
		var apiErr *onekiterrors.Error
		if !errors.As(err, &apiErr) {
			t.Fatalf("GetSessionCash: unexpected error %v", err)
		}
		return nil, int(apiErr.GetStatusCode())
	}

	for _, tc := range []struct {
		name    string
		ctx     context.Context
		session int64
		want    int
	}{
		{"owner reads their own session", caller(owner, true, false, nil), sessionOf(owner), http.StatusOK},
		{"admin reads their own session", caller(admin, false, true, nil), sessionOf(admin), http.StatusOK},
		{"member with the cashier permission reads their own session", caller(cashier, false, false, cashierScopes, "pos:orders:create"), sessionOf(cashier), http.StatusOK},
		{"member without the cashier permission is refused", caller(noRole, false, false, nil), sessionOf(noRole), http.StatusForbidden},
		{"member with the permission but no location is refused", caller(cashier, false, false, nil, "pos:orders:create"), sessionOf(cashier), http.StatusForbidden},
		{"member cannot read a colleague's session", caller(cashier, false, false, cashierScopes, "pos:orders:create"), sessionOf(owner), http.StatusNotFound},
		{"owner cannot read a cashier's session either", caller(owner, true, false, nil), sessionOf(cashier), http.StatusNotFound},
	} {
		t.Run(tc.name, func(t *testing.T) {
			res, status := read(tc.ctx, tc.session)
			if status != tc.want {
				t.Fatalf("status = %d, want %d", status, tc.want)
			}
			if tc.want == http.StatusOK {
				if got := res.GetCash().GetExpectedCash(); got != 52.5 {
					t.Fatalf("expected cash = %v, want 52.5 (40 float + 12.50 cash sale)", got)
				}
			}
		})
	}
}
