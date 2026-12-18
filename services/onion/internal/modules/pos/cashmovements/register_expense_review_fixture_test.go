package cashmovements_test

import (
	"context"
	"database/sql"
	"encoding/json"
	"errors"
	"fmt"
	"net/http"
	"net/http/httptest"
	"strings"
	"sync"
	"testing"
	"time"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/finance"
	"github.com/voxire/onion/internal/modules/finance/expenses"
	"github.com/voxire/onion/internal/modules/finance/invoices"
	"github.com/voxire/onion/internal/modules/pos/audit"
	"github.com/voxire/onion/internal/modules/pos/cashmovements"
	"github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/currency"
	"github.com/voxire/onion/internal/platform/eventbus"
	"github.com/voxire/onion/internal/testutil"
)

// baseQuotes gives each business its own currency. No currency has a rate in
// use, so a value only ever comes from the rate a manager gives.
type baseQuotes map[int64]string

func (q baseQuotes) Quote(_ context.Context, businessID int64, code string) (currency.Quote, error) {
	base, _ := currency.Lookup(q[businessID])
	known, ok := currency.Lookup(code)
	if !ok {
		known = currency.Currency{Code: code, MinorUnits: 2}
	}
	return currency.Quote{Base: base, Currency: known, Accepted: true}, nil
}

// flakyEntries is the POS side, with a switch that makes it unreachable.
type flakyEntries struct {
	poscontract.RegisterExpenseReviews
	mu   sync.Mutex
	down bool
}

func (f *flakyEntries) set(down bool) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.down = down
}

func (f *flakyEntries) ApplyExpenseReview(ctx context.Context, businessID int64, review poscontract.RegisterExpenseReview) error {
	f.mu.Lock()
	down := f.down
	f.mu.Unlock()
	if down {
		return errors.New("the POS is down")
	}
	return f.RegisterExpenseReviews.ApplyExpenseReview(ctx, businessID, review)
}

type reviewer struct {
	business, user, location int64
	currency                 string
}

// reviews is two businesses, one in dollars and one in dinars, whose till
// expenses are reviewed through the real Finance API and followed by the real
// Register entries and POS History.
type reviews struct {
	db       *sql.DB
	mux      *http.ServeMux
	expenses *expenses.Module
	entries  *flakyEntries
	usd, kwd reviewer
}

func newReviews(t *testing.T) *reviews {
	t.Helper()
	db := testutil.OpenDB(t)
	ctx := context.Background()
	base := int64(991_000_000) + time.Now().UnixNano()/1000%400_000*2
	quotes := baseQuotes{base: "USD", base + 1: "KWD"}
	f := &reviews{db: db, mux: http.NewServeMux(), expenses: expenses.NewModule(ctx, db)}
	f.usd = reviewer{business: base, user: base, currency: "USD"}
	f.kwd = reviewer{business: base + 1, user: base + 1, currency: "KWD"}
	f.entries = &flakyEntries{RegisterExpenseReviews: cashmovements.NewModule(ctx, db, quotes).WithHistory(audit.NewModule(ctx, db).History())}
	f.expenses.SetRegisterReviews(f.entries, quotes, func(_ context.Context, _, userID int64) (string, error) {
		return fmt.Sprintf("Person %d", userID), nil
	})
	f.expenses.RegisterAPI(f.mux)
	invoices.NewModule(ctx, db).RegisterAPI(f.mux)
	for _, r := range []*reviewer{&f.usd, &f.kwd} {
		testutil.GrantBusinessAccess(t, db, r.business, r.user)
		t.Cleanup(func() {
			for _, table := range []string{"finance_expenses", "finance_expense_categories", "finance_outbox", "platform_events", "pos_cash_movements", "pos_audit_log", "pos_users", "pos_locations"} {
				_, _ = db.Exec("DELETE FROM "+table+" WHERE business_id = ?", r.business)
			}
			_, _ = db.Exec(`DELETE FROM businesses WHERE id = ?`, r.business)
			_, _ = db.Exec(`DELETE FROM users WHERE id = ?`, r.user)
		})
		f.exec(t, `UPDATE businesses SET currency = ? WHERE id = ?`, r.currency, r.business)
		r.location = f.exec(t, `INSERT INTO pos_locations (owner_id, business_id, name, currency, is_active) VALUES (?, ?, ?, ?, TRUE)`,
			r.business, r.business, fmt.Sprintf("Shop %d", r.business), r.currency)
	}
	return f
}

func (f *reviews) exec(t *testing.T, query string, args ...any) int64 {
	t.Helper()
	res, err := f.db.Exec(query, args...)
	if err != nil {
		t.Fatalf("%s: %v", query, err)
	}
	id, _ := res.LastInsertId()
	return id
}

func orNull(value string) any {
	if value == "" {
		return nil
	}
	return value
}

// pay records an expense at the till and its Finance expense, as the Register
// does. value and rate are empty when no rate was known.
func (f *reviews) pay(t *testing.T, r reviewer, amount, code, value, rate string, category int64) (expense, entry int64) {
	t.Helper()
	var base string
	if value != "" {
		base = r.currency
	}
	entry = f.exec(t, `INSERT INTO pos_cash_movements (business_id, branch_id, session_id, employee_id, client_entry_id, type, amount, currency, exchange_rate, base_amount, base_currency, category_id,
			reference_number, receipt_name, description, review_status, from_place, to_place, occurred_at)
		VALUES (?, ?, 1, ?, ?, 'expense', ?, ?, ?, ?, ?, NULLIF(?, 0), 'R-1', 'Corner shop', 'Ice', 'pending', 'drawer', 'outside', NOW())`,
		r.business, r.location, r.user, fmt.Sprintf("review-%d", time.Now().UnixNano()), amount, code, orNull(rate), orNull(value), base, category)
	if err := f.expenses.RecordRegisterExpense(context.Background(), r.business, entry, poscontract.RecordedRegisterEntry{
		LocationID: r.location, Type: poscontract.RegisterEntryExpense, OccurredOn: time.Now().UTC().Format(time.DateOnly), Amount: amount, Currency: code,
		BaseAmount: value, BaseCurrency: base, ExchangeRate: rate, CategoryID: category,
		ReferenceNumber: "R-1", ReceiptName: "Corner shop", Description: "Ice",
	}); err != nil {
		t.Fatal(err)
	}
	if err := f.db.QueryRow(`SELECT id FROM finance_expenses WHERE business_id = ? AND source_id = ?`, r.business, entry).Scan(&expense); err != nil {
		t.Fatal(err)
	}
	return expense, entry
}

func (f *reviews) category(t *testing.T, r reviewer, name string) int64 {
	t.Helper()
	return f.exec(t, `INSERT INTO finance_expense_categories (owner_id, business_id, name) VALUES (?, ?, ?)`, r.business, r.business, name)
}

func as(r reviewer, access authorization.EffectiveAccess, permissions ...string) context.Context {
	access.BusinessID = r.business
	access.Apps = []authorization.EffectiveAppAccess{{AppID: authorization.AppFinance, Licensed: true, HasAccess: true, Permissions: permissions}}
	return auth.WithAuthUser(context.Background(), &auth.AuthUser{BusinessID: r.business, UserID: r.user, EffectiveAccess: &access})
}

func member(r reviewer, permissions ...string) context.Context {
	return as(r, authorization.EffectiveAccess{}, permissions...)
}

func manager(r reviewer) context.Context {
	return member(r, "finance:expenses:view", "finance:expenses:approve")
}

type answer struct {
	status int
	code   string
	raw    string
}

func (f *reviews) call(ctx context.Context, method, path, body string) answer {
	req := httptest.NewRequest(method, path, strings.NewReader(body))
	req.Header.Set("Content-Type", "application/json")
	rec := httptest.NewRecorder()
	f.mux.ServeHTTP(rec, req.WithContext(ctx))
	var refusal struct{ Code string }
	_ = json.Unmarshal(rec.Body.Bytes(), &refusal)
	return answer{status: rec.Code, code: refusal.Code, raw: rec.Body.String()}
}

func expensePath(expense int64, suffix string) string {
	return fmt.Sprintf("/finance/expenses/v1/expenses/%d%s", expense, suffix)
}

func (f *reviews) review(ctx context.Context, expense int64, body string) answer {
	return f.call(ctx, http.MethodPatch, expensePath(expense, "/review"), body)
}

func (f *reviews) mustReview(t *testing.T, r reviewer, expense int64, body string) {
	t.Helper()
	if a := f.review(manager(r), expense, body); a.status != http.StatusOK {
		t.Fatalf("review %s: %d %s", body, a.status, a.raw)
	}
}

func wantAnswer(t *testing.T, a answer, status int, code string) {
	t.Helper()
	if a.status != status || a.code != code {
		t.Fatalf("answer %d %s, want %d with code %q", a.status, a.raw, status, code)
	}
}

func want(t *testing.T, what, got, want string) {
	t.Helper()
	if got != want {
		t.Fatalf("%s\n got %s\nwant %s", what, got, want)
	}
}

func (f *reviews) scan(t *testing.T, query string, args ...any) string {
	t.Helper()
	var out sql.NullString
	if err := f.db.QueryRow(query, args...).Scan(&out); err != nil {
		t.Fatalf("%s: %v", query, err)
	}
	return out.String
}

// expense is the Finance side of a review in one line.
func (f *reviews) expense(t *testing.T, id int64) string {
	t.Helper()
	return f.scan(t, `SELECT CONCAT_WS('|', amount, currency, COALESCE(original_amount, '-'), COALESCE(original_currency, '-'), COALESCE(TRIM(TRAILING '.' FROM TRIM(TRAILING '0' FROM exchange_rate)), '-'),
		COALESCE(category_id, 0), description, COALESCE(vendor, '-'), COALESCE(reference, '-'), status, review_status, CONCAT('v', review_version), COALESCE(reviewed_by, 0), COALESCE(review_reason, '-')) FROM finance_expenses WHERE id = ?`, id)
}

// entry is the Register side: what was paid, its value, and its review.
func (f *reviews) entry(t *testing.T, id int64) string {
	t.Helper()
	return f.scan(t, `SELECT CONCAT_WS('|', amount, currency, COALESCE(base_amount, '-'), base_currency, COALESCE(TRIM(TRAILING '.' FROM TRIM(TRAILING '0' FROM exchange_rate)), '-'),
		COALESCE(category_id, 0), description, review_status, CONCAT('v', review_version), COALESCE(reviewed_by, 0)) FROM pos_cash_movements WHERE id = ?`, id)
}

// recordedLine is the line the Register wrote when the entry was recorded.
func (f *reviews) recordedLine(t *testing.T, r reviewer, entry int64) int64 {
	t.Helper()
	return f.exec(t, `INSERT INTO pos_audit_log (business_id, branch_id, employee_id, action, entity_type, entity_id, history_key)
		VALUES (?, ?, ?, 'register.entry.recorded', 'register_entry', ?, ?)`, r.business, r.location, r.user, entry, fmt.Sprintf("register.entry.recorded:%d", entry))
}

// historyLine is one review in the History. corrects is 0 when it points to no
// earlier line.
type historyLine struct {
	id, corrects  int64
	reason        string
	before, after map[string]any
}

func (f *reviews) history(t *testing.T, r reviewer, entry int64) []historyLine {
	t.Helper()
	rows, err := f.db.Query(`SELECT id, COALESCE(corrects_id, 0), reason, before_state, after_state FROM pos_audit_log
		WHERE business_id = ? AND branch_id = ? AND entity_id = ? AND action = 'register.entry.reviewed' AND employee_id = ? ORDER BY id`, r.business, r.location, entry, r.user)
	if err != nil {
		t.Fatal(err)
	}
	defer func() { _ = rows.Close() }()
	var lines []historyLine
	for rows.Next() {
		var line historyLine
		var before, after []byte
		if err := rows.Scan(&line.id, &line.corrects, &line.reason, &before, &after); err != nil {
			t.Fatal(err)
		}
		if err := errors.Join(json.Unmarshal(before, &line.before), json.Unmarshal(after, &line.after)); err != nil {
			t.Fatal(err)
		}
		lines = append(lines, line)
	}
	if err := rows.Err(); err != nil {
		t.Fatal(err)
	}
	return lines
}

// work is the worker: it relays and delivers every waiting fact of Finance.
func (f *reviews) work(t *testing.T, business int64, subscribers ...eventbus.EventSubscriber) {
	t.Helper()
	dispatcher := eventbus.NewDispatcher(f.db, subscribers...).WithSources(finance.Facts(f.db))
	for range 50 {
		if f.scan(t, `SELECT (SELECT COUNT(*) FROM finance_outbox WHERE business_id = ? AND relayed_at IS NULL) + (SELECT COUNT(*) FROM platform_events WHERE business_id = ? AND dispatched_at IS NULL)`, business, business) == "0" {
			return
		}
		if _, err := dispatcher.DispatchBatch(context.Background()); err != nil {
			t.Logf("dispatch batch: %v", err)
		}
	}
	t.Fatal("the facts were not dispatched")
}
