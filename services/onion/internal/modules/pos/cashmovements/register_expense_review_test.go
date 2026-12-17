package cashmovements_test

import (
	"context"
	"encoding/json"
	"fmt"
	"net/http"
	"slices"
	"strings"
	"sync"
	"testing"
	"time"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/finance/accounts"
	"github.com/voxire/onion/internal/modules/finance/journal"
	"github.com/voxire/onion/internal/platform/authorization"
)

// correct is the body of a correction. The vendor and the reference are
// corrected every time.
func correct(version int, category int64, description, reason string) string {
	return fmt.Sprintf(`{"action":"correct","review_version":%d,"category_id":"%d","description":%q,"vendor":"Abou Ali","reference":"R-2","reason":%q}`, version, category, description, reason)
}

// value gives an expense its rate and leaves the rest as recorded.
func value(rate string) string {
	return fmt.Sprintf(`{"action":"correct","review_version":0,"description":"Ice","vendor":"Corner shop","reference":"R-1","reason":"Rate of the day","exchange_rate":%q}`, rate)
}

const confirm = `{"action":"confirm","review_version":0}`

func TestConfirmingATillExpenseKeepsItAsRecorded(t *testing.T) {
	f := newReviews(t)
	expense, entry := f.pay(t, f.usd, "1000000.000", "LBP", "11.170", "89500", 0)
	f.mustReview(t, f.usd, expense, confirm)

	want(t, "expense", f.expense(t, expense), fmt.Sprintf("11.170|USD|1000000.000|LBP|89500|0|Ice|Corner shop|R-1|approved|approved|v1|%d|-", f.usd.user))
	want(t, "entry", f.entry(t, entry), fmt.Sprintf("1000000.000|LBP|11.170|USD|89500|0|Ice|approved|v1|%d", f.usd.user))
	lines := f.history(t, f.usd, entry)
	if len(lines) != 1 || lines[0].before["review_status"] != "pending" || lines[0].after["review_status"] != "approved" ||
		lines[0].after["amount"] != "1000000.00" || lines[0].after["base_amount"] != "11.17" || lines[0].after["reviewed_by"] != fmt.Sprintf("Person %d", f.usd.user) {
		t.Fatalf("history %+v", lines)
	}
	// The fact that follows finds it all done.
	f.work(t, f.usd.business, f.expenses)
	if lines := f.history(t, f.usd, entry); len(lines) != 1 {
		t.Fatalf("%d lines after the fact, want 1", len(lines))
	}
}

// A second correction keeps the first one's line, and neither touches what was
// paid, its value or the journal.
func TestEveryCorrectionOfATillExpenseHasItsOwnHistoryLine(t *testing.T) {
	f := newReviews(t)
	ctx := context.Background()
	accountsModule, journalModule := accounts.NewModule(ctx, f.db), journal.NewModule(ctx, f.db)
	journalModule.SetLedgerAccountProvider(accountsModule.LedgerAccountProvider())
	journalModule.SetRegisterAccountProvider(accountsModule.RegisterAccountProvider())
	first, second := f.category(t, f.usd, "Cleaning"), f.category(t, f.usd, "Food")
	expense, entry := f.pay(t, f.usd, "12.500", "USD", "12.500", "1", first)

	f.mustReview(t, f.usd, expense, correct(0, second, " Ice cubes ", "Wrong category"))
	f.mustReview(t, f.usd, expense, correct(1, second, "Dry ice", "Wrong text"))

	want(t, "expense", f.expense(t, expense), fmt.Sprintf("12.500|USD|-|-|-|%d|Dry ice|Abou Ali|R-2|approved|approved|v2|%d|Wrong text", second, f.usd.user))
	// The cashier's own words stay on the entry. The History has the new ones.
	want(t, "entry", f.entry(t, entry), fmt.Sprintf("12.500|USD|12.500|USD|1|%d|Ice|approved|v2|%d", second, f.usd.user))
	lines := f.history(t, f.usd, entry)
	if len(lines) != 2 {
		t.Fatalf("history %+v, want both corrections", lines)
	}
	one, two := lines[0], lines[1]
	if one.reason != "Wrong category" || one.before["category"] != "Cleaning" || one.after["category"] != "Food" || one.before["description"] != "Ice" ||
		one.after["description"] != "Ice cubes" || one.after["receipt_name"] != "Abou Ali" || one.after["reference_number"] != "R-2" {
		t.Errorf("first line %+v", one)
	}
	if two.reason != "Wrong text" || two.before["description"] != "Ice cubes" || two.after["description"] != "Dry ice" || two.before["category"] != "Food" {
		t.Errorf("second line %+v", two)
	}

	f.work(t, f.usd.business, journalModule, f.expenses)
	if err := journalModule.LedgerSyncer().SyncOperationalPostings(ctx, f.usd.business); err != nil {
		t.Fatal(err)
	}
	if n := f.scan(t, `SELECT COUNT(*) FROM finance_journal_entries WHERE business_id = ?`, f.usd.business); n != "0" {
		t.Fatalf("the corrections posted %s journal entries", n)
	}
}

// The History is never rewritten: a review points to the line it corrects, the
// recorded entry first and then the review before it. A line that is missing,
// or is another business's, leaves the review without a link and nothing else.
func TestAReviewPointsToTheHistoryLineItCorrects(t *testing.T) {
	f := newReviews(t)
	expense, entry := f.pay(t, f.usd, "5.000", "USD", "5.000", "1", 0)
	recorded := f.recordedLine(t, f.usd, entry)
	f.mustReview(t, f.usd, expense, correct(0, 0, "Water", "Wrong text"))
	f.mustReview(t, f.usd, expense, correct(1, 0, "Milk", "Wrong again"))
	lines := f.history(t, f.usd, entry)
	if len(lines) != 2 || lines[0].corrects != recorded || lines[1].corrects != lines[0].id {
		t.Fatalf("recorded line %d, then %+v", recorded, lines)
	}

	alone, aloneEntry := f.pay(t, f.usd, "5.000", "USD", "5.000", "1", 0)
	f.recordedLine(t, f.kwd, aloneEntry)
	f.mustReview(t, f.usd, alone, confirm)
	if lines := f.history(t, f.usd, aloneEntry); len(lines) != 1 || lines[0].corrects != 0 {
		t.Fatalf("with no recorded line of its own: %+v", lines)
	}
}

// waiting reads the dashboard the way a Finance owner does.
func (f *reviews) waiting(t *testing.T, r reviewer) string {
	t.Helper()
	a := f.call(as(r, authorization.EffectiveAccess{IsOwner: true}), http.MethodGet, "/finance/dashboard/v1/dashboard", "")
	var figures struct {
		Pending float64 `json:"pending_expenses"`
		Count   string  `json:"pending_expense_count"`
		Spent   float64 `json:"total_expenses_mtd"`
	}
	if err := json.Unmarshal([]byte(a.raw), &figures); err != nil || a.status != http.StatusOK {
		t.Fatalf("dashboard: %v, %d %s", err, a.status, a.raw)
	}
	return fmt.Sprintf("%v waiting over %s, %v spent", figures.Pending, figures.Count, figures.Spent)
}

// The value is the server's, rounded to the business's own decimals the way the
// till rounds it, and the expense counts from then on.
func TestARateGivesAnUnvaluedTillExpenseItsValue(t *testing.T) {
	f := newReviews(t)
	lira, liraEntry := f.pay(t, f.usd, "100000000.000", "LBP", "", "", 0)
	dollars, dollarEntry := f.pay(t, f.kwd, "10.000", "USD", "", "", 0)
	want(t, "before", f.waiting(t, f.usd), "0 waiting over 1, 0 spent")

	wantAnswer(t, f.review(manager(f.usd), lira, confirm), http.StatusConflict, "expense_not_valued")
	wantAnswer(t, f.review(manager(f.usd), lira, correct(0, 0, "Ice", "No rate given")), http.StatusConflict, "expense_not_valued")
	for _, rate := range []string{"0", "-1", "abc", "1e3"} {
		wantAnswer(t, f.review(manager(f.usd), lira, value(rate)), http.StatusBadRequest, "invalid_exchange_rate")
	}
	want(t, "refused", f.expense(t, lira), "100000000.000|LBP|100000000.000|LBP|-|0|Ice|Corner shop|R-1|pending|pending|v0|0|-")

	f.mustReview(t, f.usd, lira, value("89500.00"))
	f.mustReview(t, f.kwd, dollars, value("3.25"))

	want(t, "lira", f.expense(t, lira), fmt.Sprintf("1117.320|USD|100000000.000|LBP|89500|0|Ice|Corner shop|R-1|approved|approved|v1|%d|Rate of the day", f.usd.user))
	want(t, "lira entry", f.entry(t, liraEntry), fmt.Sprintf("100000000.000|LBP|1117.320|USD|89500|0|Ice|approved|v1|%d", f.usd.user))
	want(t, "dollars", f.expense(t, dollars), fmt.Sprintf("3.077|KWD|10.000|USD|3.25|0|Ice|Corner shop|R-1|approved|approved|v1|%d|Rate of the day", f.kwd.user))
	want(t, "dollar entry", f.entry(t, dollarEntry), fmt.Sprintf("10.000|USD|3.077|KWD|3.25|0|Ice|approved|v1|%d", f.kwd.user))
	want(t, "after", f.waiting(t, f.usd), "0 waiting over 0, 1117.32 spent")

	lines := f.history(t, f.usd, liraEntry)
	if len(lines) != 1 || lines[0].before["base_amount"] != nil || lines[0].after["base_amount"] != "1117.32" || lines[0].after["exchange_rate"] != "89500" {
		t.Fatalf("history %+v", lines)
	}
}

func TestATillExpenseInTheBusinessCurrencyTakesNoRate(t *testing.T) {
	f := newReviews(t)
	expense, _ := f.pay(t, f.usd, "5.000", "USD", "5.000", "1", 0)
	wantAnswer(t, f.review(manager(f.usd), expense, value("2")), http.StatusConflict, "exchange_rate_not_needed")
	want(t, "expense", f.expense(t, expense), "5.000|USD|-|-|-|0|Ice|Corner shop|R-1|approved|pending|v0|0|-")
}

func TestAReviewOfAnOlderVersionIsRefusedAndARepeatWritesNothing(t *testing.T) {
	f := newReviews(t)
	expense, entry := f.pay(t, f.usd, "5.000", "USD", "5.000", "1", 0)
	for range 2 {
		f.mustReview(t, f.usd, expense, correct(0, 0, "Water", "Wrong text"))
	}
	after := f.expense(t, expense)
	want(t, "once", after, fmt.Sprintf("5.000|USD|-|-|-|0|Water|Abou Ali|R-2|approved|approved|v1|%d|Wrong text", f.usd.user))

	for name, stale := range map[string]string{
		"confirm":            confirm,
		"another correction": correct(0, 0, "Milk", "Wrong text"),
		"a version to come":  correct(7, 0, "Milk", "Wrong text"),
	} {
		if a := f.review(manager(f.usd), expense, stale); a.status != http.StatusConflict || a.code != "expense_review_stale" {
			t.Errorf("%s: %d %s", name, a.status, a.raw)
		}
	}
	wantAnswer(t, f.review(manager(f.usd), expense, correct(1, 0, "Water", "Same again")), http.StatusConflict, "nothing_to_correct")
	want(t, "after the refusals", f.expense(t, expense), after)
	if lines := f.history(t, f.usd, entry); len(lines) != 1 {
		t.Fatalf("%d History lines, want 1", len(lines))
	}
	if n := f.scan(t, `SELECT COUNT(*) FROM finance_outbox WHERE business_id = ?`, f.usd.business); n != "1" {
		t.Fatalf("%s facts, want 1", n)
	}
}

func TestAReviewThatCouldNeverBeTakenIsABadRequest(t *testing.T) {
	f := newReviews(t)
	expense, _ := f.pay(t, f.usd, "5.000", "USD", "5.000", "1", 0)
	for name, body := range map[string]string{
		"no version":     `{"action":"confirm"}`,
		"unknown action": `{"action":"reject","review_version":0}`,
		"no reason":      correct(0, 0, "Water", "  "),
		"no description": correct(0, 0, " ", "Why"),
		"long reason":    correct(0, 0, "Water", strings.Repeat("ا", 256)),
	} {
		if a := f.review(manager(f.usd), expense, body); a.status != http.StatusBadRequest {
			t.Errorf("%s: %d %s", name, a.status, a.raw)
		}
	}
	f.mustReview(t, f.usd, expense, correct(0, 0, "Water", strings.Repeat("ا", 255)))
}

// Managers who decide at the same moment: the same decision is one review, and
// of two different ones the first stands.
func TestManagersReviewingAtTheSameMoment(t *testing.T) {
	f := newReviews(t)
	race := func(expense int64, bodies ...string) []int {
		var wg sync.WaitGroup
		statuses := make([]int, len(bodies))
		for i, body := range bodies {
			wg.Add(1)
			go func() {
				defer wg.Done()
				statuses[i] = f.review(manager(f.usd), expense, body).status
			}()
		}
		wg.Wait()
		slices.Sort(statuses)
		return statuses
	}
	same, sameEntry := f.pay(t, f.usd, "5.000", "USD", "5.000", "1", 0)
	if got := race(same, confirm, confirm, confirm, confirm, confirm, confirm); !slices.Equal(got, []int{200, 200, 200, 200, 200, 200}) {
		t.Errorf("confirming together: %v", got)
	}
	split, splitEntry := f.pay(t, f.usd, "5.000", "USD", "5.000", "1", 0)
	if got := race(split, correct(0, 0, "Water", "One"), correct(0, 0, "Milk", "Two")); !slices.Equal(got, []int{200, 409}) {
		t.Errorf("correcting apart: %v", got)
	}
	for expense, entry := range map[int64]int64{same: sameEntry, split: splitEntry} {
		if version := f.scan(t, `SELECT review_version FROM finance_expenses WHERE id = ?`, expense); version != "1" {
			t.Errorf("expense %d is at version %s", expense, version)
		}
		if lines := f.history(t, f.usd, entry); len(lines) != 1 {
			t.Errorf("expense %d has %d History lines", expense, len(lines))
		}
	}
}

func TestAReviewStaysInsideItsBusiness(t *testing.T) {
	f := newReviews(t)
	expense, entry := f.pay(t, f.usd, "5.000", "USD", "5.000", "1", 0)
	theirs := f.category(t, f.kwd, "Theirs")
	before, entryBefore := f.expense(t, expense), f.entry(t, entry)

	for _, body := range []string{confirm, correct(0, 0, "Water", "Why")} {
		other, unknown := f.review(manager(f.kwd), expense, body), f.review(manager(f.kwd), 1<<60, body)
		if other.status != http.StatusNotFound || other.status != unknown.status || other.raw != unknown.raw {
			t.Errorf("another business's expense: %d %s, an unknown one: %d %s", other.status, other.raw, unknown.status, unknown.raw)
		}
	}
	wantAnswer(t, f.review(manager(f.usd), expense, correct(0, theirs, "Water", "Why")), http.StatusBadRequest, "expense_category_not_found")
	want(t, "expense", f.expense(t, expense), before)

	// A review never reaches an entry of another business either.
	if err := f.entries.ApplyExpenseReview(context.Background(), f.kwd.business, poscontract.RegisterExpenseReview{
		EntryID: entry, Version: 1, ReviewedBy: f.kwd.user, ReviewedAt: time.Now(), After: poscontract.RegisterExpenseState{ReviewStatus: "approved"},
	}); err != nil {
		t.Fatal(err)
	}
	want(t, "entry", f.entry(t, entry), entryBefore)
	if n := f.scan(t, `SELECT COUNT(*) FROM pos_audit_log WHERE entity_id = ? AND action = 'register.entry.reviewed'`, entry); n != "0" {
		t.Fatalf("%s History lines", n)
	}
}

func TestWhoMayReviewATillExpense(t *testing.T) {
	f := newReviews(t)
	for name, c := range map[string]struct {
		ctx    context.Context
		status int
	}{
		"owner":                     {as(f.usd, authorization.EffectiveAccess{IsOwner: true}), http.StatusOK},
		"admin":                     {as(f.usd, authorization.EffectiveAccess{IsAdmin: true}), http.StatusOK},
		"member who may approve":    {member(f.usd, "finance:expenses:approve"), http.StatusOK},
		"member who may only write": {member(f.usd, "finance:expenses:view", "finance:expenses:create"), http.StatusForbidden},
		"member with no role":       {member(f.usd), http.StatusForbidden},
	} {
		expense, _ := f.pay(t, f.usd, "5.000", "USD", "5.000", "1", 0)
		if a := f.review(c.ctx, expense, confirm); a.status != c.status {
			t.Errorf("%s: %d %s, want %d", name, a.status, a.raw, c.status)
		}
		reviewed := f.scan(t, `SELECT review_status FROM finance_expenses WHERE id = ?`, expense) == "approved"
		if reviewed != (c.status == http.StatusOK) {
			t.Errorf("%s: reviewed = %v", name, reviewed)
		}
	}
}

// The POS cannot be reached while a manager corrects twice. Both reviews stand
// in Finance, and the worker brings the entry and both lines afterwards.
func TestTheRegisterCatchesUpFromTheFacts(t *testing.T) {
	f := newReviews(t)
	expense, entry := f.pay(t, f.usd, "1000000.000", "LBP", "", "", 0)
	untouched := f.entry(t, entry)
	f.entries.set(true)
	f.mustReview(t, f.usd, expense, value("89500"))
	f.mustReview(t, f.usd, expense, correct(1, 0, "Water", "Wrong text"))
	want(t, "entry while the POS is down", f.entry(t, entry), untouched)

	f.entries.set(false)
	f.work(t, f.usd.business, f.expenses)
	done := fmt.Sprintf("1000000.000|LBP|11.170|USD|89500|0|Ice|approved|v2|%d", f.usd.user)
	want(t, "entry after the worker", f.entry(t, entry), done)
	if lines := f.history(t, f.usd, entry); len(lines) != 2 || lines[0].reason != "Rate of the day" || lines[1].reason != "Wrong text" {
		t.Fatalf("history %+v, want both in order", lines)
	}

	// An older review that arrives last changes nothing.
	if err := f.entries.ApplyExpenseReview(context.Background(), f.usd.business, poscontract.RegisterExpenseReview{
		ExpenseID: expense, EntryID: entry, Version: 1, ReviewedBy: f.usd.user, ReviewedAt: time.Now(), Reason: "Late",
		After: poscontract.RegisterExpenseState{BaseAmount: "99.000", BaseCurrency: "USD", ExchangeRate: "1", ReviewStatus: "approved"},
	}); err != nil {
		t.Fatal(err)
	}
	want(t, "entry after an older review", f.entry(t, entry), done)
	if lines := f.history(t, f.usd, entry); len(lines) != 2 {
		t.Fatalf("%d lines after an older review", len(lines))
	}
}

// A worker from before this release does not know the fact and marks it done.
// The next time anyone opens the expense the entry catches up all the same.
func TestTheRegisterCatchesUpAfterAWorkerThatDidNotKnowTheFact(t *testing.T) {
	f := newReviews(t)
	expense, entry := f.pay(t, f.usd, "5.000", "USD", "5.000", "1", 0)
	f.entries.set(true)
	f.mustReview(t, f.usd, expense, confirm)
	f.mustReview(t, f.usd, expense, correct(1, 0, "Water", "Wrong text"))
	f.work(t, f.usd.business)
	f.entries.set(false)
	want(t, "entry", f.entry(t, entry), "5.000|USD|5.000|USD|1|0|Ice|pending|v0|0")

	if a := f.call(manager(f.usd), http.MethodGet, expensePath(expense, ""), ""); a.status != http.StatusOK {
		t.Fatalf("open the expense: %d %s", a.status, a.raw)
	}
	want(t, "entry once opened", f.entry(t, entry), fmt.Sprintf("5.000|USD|5.000|USD|1|0|Ice|approved|v2|%d", f.usd.user))
	if lines := f.history(t, f.usd, entry); len(lines) != 2 {
		t.Fatalf("history %+v, want both", lines)
	}
}

// The till's photo may arrive while a manager is looking at the expense. It
// neither makes their version stale nor is lost to their review.
func TestALateReceiptPhotoAndAReviewBothStay(t *testing.T) {
	f := newReviews(t)
	expense, entry := f.pay(t, f.usd, "5.000", "USD", "5.000", "1", 0)
	if err := f.expenses.RecordRegisterExpense(context.Background(), f.usd.business, entry, poscontract.RecordedRegisterEntry{
		Type: poscontract.RegisterEntryExpense, OccurredOn: "2026-12-15", Amount: "5", Currency: "USD", BaseAmount: "5", BaseCurrency: "USD", Description: "Ice", ReceiptURL: "https://files.example/r.jpg",
	}); err != nil {
		t.Fatal(err)
	}
	f.mustReview(t, f.usd, expense, correct(0, 0, "Water", "Wrong text"))
	if url := f.scan(t, `SELECT receipt_url FROM finance_expenses WHERE id = ?`, expense); url != "https://files.example/r.jpg" {
		t.Fatalf("receipt %q", url)
	}
}

func (f *reviews) open(t *testing.T, expense int64) map[string]any {
	t.Helper()
	a := f.call(member(f.usd, "finance:expenses:view"), http.MethodGet, expensePath(expense, ""), "")
	var body struct {
		Register map[string]any `json:"register"`
	}
	if err := json.Unmarshal([]byte(a.raw), &body); err != nil || a.status != http.StatusOK {
		t.Fatalf("detail: %d %s", a.status, a.raw)
	}
	return body.Register
}

func TestTheDetailShowsWhoPaidWhereAndWhoReviewed(t *testing.T) {
	f := newReviews(t)
	f.exec(t, `INSERT INTO pos_users (owner_id, business_id, user_id, location_id, name) VALUES (?, ?, ?, ?, 'Rana')`, f.usd.business, f.usd.business, f.usd.user, f.usd.location)
	expense, _ := f.pay(t, f.usd, "1000000.000", "LBP", "", "", 0)
	before := f.open(t, expense)
	if before["cashier_name"] != "Rana" || before["location_name"] != fmt.Sprintf("Shop %d", f.usd.business) || before["base_currency"] != "USD" || before["needs_rate"] != true || before["reviewed_by_name"] != nil {
		t.Fatalf("register %v", before)
	}
	f.mustReview(t, f.usd, expense, value("89500"))
	// The API leaves a false out of its answer.
	after := f.open(t, expense)
	if after["needs_rate"] != nil || after["reviewed_by_name"] != fmt.Sprintf("Person %d", f.usd.user) || after["review_reason"] != "Rate of the day" || after["reviewed_at"] == nil {
		t.Fatalf("register after the review %v", after)
	}

	typed := f.exec(t, `INSERT INTO finance_expenses (owner_id, business_id, description, amount, expense_date) VALUES (1, ?, 'Rent', 5, '2026-12-01')`, f.usd.business)
	if register := f.open(t, typed); register != nil {
		t.Fatalf("an expense typed in Finance has %v", register)
	}
}

// The actions meant for an expense typed in Finance refuse one from the till
// and name the review. On their own kind they work as they did.
func TestTheGeneralActionsLeaveTillExpensesToTheReview(t *testing.T) {
	f := newReviews(t)
	ctx := member(f.usd, "finance:expenses:view", "finance:expenses:create", "finance:expenses:approve")
	const edit = `{"amount":9,"currency":"USD","description":"Edited","payment_method":"cash","expense_date":"2026-12-01"}`
	valued, _ := f.pay(t, f.usd, "5.000", "USD", "5.000", "1", 0)
	unvalued, _ := f.pay(t, f.usd, "1000000.000", "LBP", "", "", 0)
	for _, id := range []int64{valued, unvalued} {
		before := f.expense(t, id)
		for _, c := range []struct{ method, path, body, code string }{
			{http.MethodPut, expensePath(id, ""), edit, "register_expense_needs_review"},
			{http.MethodPatch, expensePath(id, "/status"), `{"status":"approved"}`, "register_expense_needs_review"},
			{http.MethodPatch, expensePath(id, "/status"), `{"status":"rejected"}`, "register_expense_not_rejectable"},
			{http.MethodDelete, expensePath(id, ""), "", "register_expense_not_deletable"},
		} {
			wantAnswer(t, f.call(ctx, c.method, c.path, c.body), http.StatusConflict, c.code)
		}
		want(t, "till expense", f.expense(t, id), before)
	}

	typed := func() int64 {
		return f.exec(t, `INSERT INTO finance_expenses (owner_id, business_id, description, amount, currency, expense_date) VALUES (1, ?, 'Rent', 5, 'USD', '2026-12-01')`, f.usd.business)
	}
	approve, reject, remove := typed(), typed(), typed()
	wantAnswer(t, f.review(ctx, approve, confirm), http.StatusConflict, "not_register_expense")
	for _, c := range []struct{ method, path, body string }{
		{http.MethodPut, expensePath(approve, ""), edit},
		{http.MethodPatch, expensePath(approve, "/status"), `{"status":"approved"}`},
		{http.MethodPatch, expensePath(reject, "/status"), `{"status":"rejected"}`},
		{http.MethodDelete, expensePath(remove, ""), ""},
	} {
		if a := f.call(ctx, c.method, c.path, c.body); a.status != http.StatusOK {
			t.Errorf("%s %s: %d %s", c.method, c.path, a.status, a.raw)
		}
	}
	want(t, "approved", f.expense(t, approve), "9.000|USD|-|-|-|0|Edited|-|-|approved|none|v0|0|-")
	want(t, "rejected", f.expense(t, reject), "5.000|USD|-|-|-|0|Rent|-|-|rejected|none|v0|0|-")
	if n := f.scan(t, `SELECT COUNT(*) FROM finance_expenses WHERE id = ?`, remove); n != "0" {
		t.Error("the typed expense was not deleted")
	}
	// Approved, it is as locked as before.
	if a := f.call(ctx, http.MethodPut, expensePath(approve, ""), edit); a.status != http.StatusConflict || a.code != "" {
		t.Errorf("edit once approved: %d %s", a.status, a.raw)
	}
}
