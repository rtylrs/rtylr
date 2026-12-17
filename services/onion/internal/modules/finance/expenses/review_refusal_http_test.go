package expenses

import (
	"context"
	"encoding/json"
	"fmt"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"time"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/testutil"
)

// The Portal translates a refused review by its code, so the code has to
// reach the response beside the message.
func TestARefusedReviewSendsItsCode(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	business, user := int64(996_000_000)+time.Now().UnixNano()%1_000_000, int64(907_401)
	testutil.GrantBusinessAccess(t, db, business, user)
	t.Cleanup(func() { _, _ = db.Exec(`DELETE FROM finance_expenses WHERE business_id = ?`, business) })
	module := NewModule(ctx, db)
	if err := module.RecordRegisterExpense(ctx, business, 71, poscontract.RecordedRegisterEntry{
		Type: poscontract.RegisterEntryExpense, OccurredOn: "2026-12-15", Amount: "1000000", Currency: "LBP", Description: "Taxi",
	}); err != nil {
		t.Fatal(err)
	}
	var id int64
	if err := db.QueryRow(`SELECT id FROM finance_expenses WHERE business_id = ?`, business).Scan(&id); err != nil {
		t.Fatal(err)
	}
	mux := http.NewServeMux()
	module.RegisterAPI(mux)
	signedIn := auth.WithAuthUser(ctx, &auth.AuthUser{BusinessID: business, UserID: user, EffectiveAccess: &authorization.EffectiveAccess{
		BusinessID: business,
		Apps: []authorization.EffectiveAppAccess{{
			AppID: authorization.AppFinance, Licensed: true, HasAccess: true, Permissions: []string{"finance:expenses:approve"},
		}},
	}})

	for status, code := range map[string]string{"approved": "register_expense_needs_review", "rejected": "register_expense_not_rejectable"} {
		req := httptest.NewRequest(http.MethodPatch, fmt.Sprintf("/finance/expenses/v1/expenses/%d/status", id), strings.NewReader(fmt.Sprintf(`{"status":%q}`, status)))
		req.Header.Set("Content-Type", "application/json")
		rec := httptest.NewRecorder()
		mux.ServeHTTP(rec, req.WithContext(signedIn))
		var body struct{ Message, Code string }
		if err := json.Unmarshal(rec.Body.Bytes(), &body); err != nil {
			t.Fatalf("%s: %v in %s", status, err, rec.Body)
		}
		if rec.Code != http.StatusConflict || body.Code != code || body.Message == "" {
			t.Errorf("%s: %d %s, want 409 with code %q and a message", status, rec.Code, rec.Body, code)
		}
	}
}

// A till expense can never be deleted, approved or not, and the Portal says
// so in the reader's language by the code.
func TestARefusedDeleteOfATillExpenseSendsItsCode(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	business, user := int64(996_000_000)+time.Now().UnixNano()%1_000_000, int64(907_402)
	testutil.GrantBusinessAccess(t, db, business, user)
	t.Cleanup(func() { _, _ = db.Exec(`DELETE FROM finance_expenses WHERE business_id = ?`, business) })
	module := NewModule(ctx, db)
	mux := http.NewServeMux()
	module.RegisterAPI(mux)
	signedIn := auth.WithAuthUser(ctx, &auth.AuthUser{BusinessID: business, UserID: user, EffectiveAccess: &authorization.EffectiveAccess{
		BusinessID: business,
		Apps: []authorization.EffectiveAppAccess{{
			AppID: authorization.AppFinance, Licensed: true, HasAccess: true, Permissions: []string{"finance:expenses:create"},
		}},
	}})
	remove := func(id int64) (int, string) {
		t.Helper()
		rec := httptest.NewRecorder()
		mux.ServeHTTP(rec, httptest.NewRequest(http.MethodDelete, fmt.Sprintf("/finance/expenses/v1/expenses/%d", id), http.NoBody).WithContext(signedIn))
		var body struct{ Code string }
		_ = json.Unmarshal(rec.Body.Bytes(), &body)
		return rec.Code, body.Code
	}

	for entry, status := range map[int64]string{81: "approved", 82: "pending"} {
		if err := module.RecordRegisterExpense(ctx, business, entry, poscontract.RecordedRegisterEntry{
			Type: poscontract.RegisterEntryExpense, OccurredOn: "2026-12-15", Amount: "5", Currency: "USD", Description: "Taxi",
		}); err != nil {
			t.Fatal(err)
		}
		var id int64
		if err := db.QueryRow(`SELECT id FROM finance_expenses WHERE business_id = ? AND source_id = ?`, business, entry).Scan(&id); err != nil {
			t.Fatal(err)
		}
		if _, err := db.Exec(`UPDATE finance_expenses SET status = ? WHERE id = ?`, status, id); err != nil {
			t.Fatal(err)
		}
		if httpStatus, code := remove(id); httpStatus != http.StatusConflict || code != "register_expense_not_deletable" {
			t.Errorf("%s till expense: %d with code %q, want 409 register_expense_not_deletable", status, httpStatus, code)
		}
	}
	for status, want := range map[string]int{"approved": http.StatusConflict, "pending": http.StatusOK} {
		res, err := db.Exec(`INSERT INTO finance_expenses (owner_id, business_id, description, amount, expense_date, status) VALUES (1, ?, 'Rent', 5, '2026-12-01', ?)`, business, status)
		if err != nil {
			t.Fatal(err)
		}
		id, _ := res.LastInsertId()
		if httpStatus, code := remove(id); httpStatus != want || code == "register_expense_not_deletable" {
			t.Errorf("%s expense entered in Finance: %d with code %q, want %d", status, httpStatus, code, want)
		}
	}
}
