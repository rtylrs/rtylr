package api

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"net/http"
	"strings"
	"testing"
	"time"

	poscontract "github.com/voxire/onion/internal/contracts/pos"
	"github.com/voxire/onion/internal/modules/finance/accounts"
	"github.com/voxire/onion/internal/modules/finance/expenses"
	"github.com/voxire/onion/internal/modules/finance/journal"
	"github.com/voxire/onion/internal/modules/pos"
	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/application"
	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/eventbus"
	"github.com/voxire/onion/internal/platform/poshistory"
	"github.com/voxire/onion/internal/testutil"
	poscashv1 "github.com/voxire/voxie/gen/go/pos/cash/v1"
)

// tillExpenses is two businesses whose tills record expenses into the real
// Finance expenses module.
type tillExpenses struct {
	db       *sql.DB
	a, b     registerTenant
	api      *CashAPI
	service  *application.Service
	expenses *expenses.Module
}

func newTillExpenses(t *testing.T) *tillExpenses {
	t.Helper()
	db := testutil.OpenDB(t)
	ctx := context.Background()
	base := int64(992_000_000) + time.Now().UnixNano()%1_000_000*2
	f := &tillExpenses{db: db, expenses: expenses.NewModule(ctx, db)}
	f.a, f.b = seedRegisterTenant(t, db, base, "USD"), seedRegisterTenant(t, db, base+1, "USD")
	t.Cleanup(func() {
		for _, business := range []int64{f.a.businessID, f.b.businessID} {
			_, _ = db.Exec(`DELETE FROM finance_expenses WHERE business_id = ?`, business)
			_, _ = db.Exec(`DELETE FROM finance_expense_categories WHERE business_id = ?`, business)
			cleanupFinance(db, business)
		}
	})
	quotes := lebanonAndKuwait()
	// Accepted, but Finance has no rate for it yet.
	quotes.accepted["EUR"] = 2
	f.service = application.NewService(ctx, infrastructure.NewRepository(db), quotes)
	f.service.SetFinancePosting(postingFor(f.a.businessID, f.b.businessID))
	f.service.SetRegisterExpenses(f.expenses)
	f.api = NewCashAPI(f.service)
	f.api.History = &memoryHistory{}
	return f
}

func (f *tillExpenses) category(t *testing.T, tenant registerTenant, name string) int64 {
	t.Helper()
	res, err := f.db.Exec(`INSERT INTO finance_expense_categories (owner_id, business_id, name) VALUES (?, ?, ?)`, tenant.businessID, tenant.businessID, name)
	if err != nil {
		t.Fatal(err)
	}
	id, _ := res.LastInsertId()
	return id
}

func expenseRequest(tenant registerTenant, code string, amount float64, categoryID int64) *poscashv1.CreateRegisterEntryRequest {
	req := entryRequest(tenant, fmt.Sprintf("exp-%d", time.Now().UnixNano()), "expense", amount)
	req.Currency = &code
	if categoryID != 0 {
		req.CategoryId = &categoryID
	}
	return req
}

// dispatch relays and delivers every waiting fact of both businesses, as the
// worker does.
func (f *tillExpenses) dispatch(t *testing.T, subscribers ...eventbus.EventSubscriber) {
	t.Helper()
	dispatcher := eventbus.NewDispatcher(f.db, subscribers...).WithSources(pos.Facts(f.db))
	for range 50 {
		if pending(t, f.db, f.a.businessID)+pending(t, f.db, f.b.businessID) == 0 {
			return
		}
		if _, err := dispatcher.DispatchBatch(context.Background()); err != nil {
			t.Logf("dispatch batch: %v", err)
		}
	}
	t.Fatal("the facts were not dispatched")
}

// rows are a business's Finance expenses, one line each.
func (f *tillExpenses) rows(t *testing.T, business int64) []string {
	t.Helper()
	rows, err := f.db.Query(`SELECT CONCAT_WS('|', source_id, source_type, COALESCE(category_id, 'none'), amount, currency, status, review_status, payment_method,
			description, COALESCE(vendor, ''), COALESCE(reference, ''), COALESCE(original_amount, ''), COALESCE(original_currency, ''), COALESCE(exchange_rate, ''), COALESCE(receipt_url, ''))
		FROM finance_expenses WHERE business_id = ? ORDER BY source_id`, business)
	if err != nil {
		t.Fatal(err)
	}
	defer func() { _ = rows.Close() }()
	var out []string
	for rows.Next() {
		var line string
		if err := rows.Scan(&line); err != nil {
			t.Fatal(err)
		}
		out = append(out, line)
	}
	if err := rows.Err(); err != nil {
		t.Fatal(err)
	}
	return out
}

func wantRows(t *testing.T, got []string, want ...string) {
	t.Helper()
	if strings.Join(got, "\n") != strings.Join(want, "\n") {
		t.Fatalf("expenses\n got %s\nwant %s", strings.Join(got, "\n     "), strings.Join(want, "\n     "))
	}
}

// The expense is in Finance as soon as the till has its answer, the fact that
// follows adds nothing, and the cash is posted once: the ledger sync that
// posts approved expenses leaves it to the Register entry.
func TestAnExpenseAtTheTillIsOneFinanceExpenseAndOnePosting(t *testing.T) {
	f := newTillExpenses(t)
	ctx := registerCtx(f.a, "pos:register:use")
	category := f.category(t, f.a, "Cleaning")

	req := expenseRequest(f.a, "USD", 12.5, category)
	description, receiptName, reference := "Floor soap", "Abou Ali Market", "INV-77"
	req.Description, req.ReceiptName, req.ReferenceNumber = &description, &receiptName, &reference
	res, err := f.api.CreateRegisterEntry(ctx, req)
	if err != nil {
		t.Fatalf("expense: %v", err)
	}
	entry := res.GetEntry()
	if entry.GetType() != "expense" || entry.GetCategoryId() != category || entry.GetFromPlace() != "drawer" || entry.GetToPlace() != "outside" {
		t.Fatalf("entry %+v", entry)
	}
	want := fmt.Sprintf("%d|pos_register_entry|%d|12.500|USD|approved|pending|cash|Floor soap|Abou Ali Market|INV-77||||", entry.GetId(), category)
	wantRows(t, f.rows(t, f.a.businessID), want)

	// The till retries what it never heard back about.
	if again, err := f.api.CreateRegisterEntry(ctx, req); err != nil || again.GetEntry().GetId() != entry.GetId() {
		t.Fatalf("retry = %v, %v", again.GetEntry().GetId(), err)
	}

	accountsModule := accounts.NewModule(context.Background(), f.db)
	journalModule := journal.NewModule(context.Background(), f.db)
	journalModule.SetLedgerAccountProvider(accountsModule.LedgerAccountProvider())
	journalModule.SetRegisterAccountProvider(accountsModule.RegisterAccountProvider())
	f.dispatch(t, journalModule, f.expenses)
	wantRows(t, f.rows(t, f.a.businessID), want)

	if err := journalModule.LedgerSyncer().SyncOperationalPostings(context.Background(), f.a.businessID); err != nil {
		t.Fatal(err)
	}
	var entries int
	var debits string
	if err := f.db.QueryRow(`SELECT COUNT(DISTINCT e.id), SUM(l.debit) FROM finance_journal_entries e JOIN finance_journal_lines l ON l.entry_id = e.id WHERE e.business_id = ?`,
		f.a.businessID).Scan(&entries, &debits); err != nil {
		t.Fatal(err)
	}
	if entries != 1 || debits != "12.500" {
		t.Fatalf("%d journal entries of %s in all, want the Register entry's 12.500 alone", entries, debits)
	}
	if other := f.rows(t, f.b.businessID); len(other) != 0 {
		t.Fatalf("the other business got %v", other)
	}
}

// Finance adds expenses up as one currency, so an expense in another is worth
// its value at the entry's rate, with what was paid beside it. One with no
// rate waits, out of the totals, for Finance to value it.
func TestAnExpenseInAnotherCurrencyIsValuedAtTheEntrysRate(t *testing.T) {
	f := newTillExpenses(t)
	ctx := registerCtx(f.a, "pos:register:use")
	var ids []int64
	for _, paid := range []struct {
		code   string
		amount float64
	}{{"LBP", 100_000_000}, {"KWD", 1.235}, {"EUR", 20}} {
		res, err := f.api.CreateRegisterEntry(ctx, expenseRequest(f.a, paid.code, paid.amount, 0))
		if err != nil {
			t.Fatalf("%s: %v", paid.code, err)
		}
		ids = append(ids, res.GetEntry().GetId())
	}
	var location string
	if err := f.db.QueryRow(`SELECT name FROM pos_locations WHERE id = ?`, f.a.branchID).Scan(&location); err != nil {
		t.Fatal(err)
	}
	wantRows(
		t, f.rows(t, f.a.businessID),
		fmt.Sprintf("%d|pos_register_entry|none|1117.320|USD|approved|pending|cash|%s|||100000000.000|LBP|89500.0000000000|", ids[0], location),
		fmt.Sprintf("%d|pos_register_entry|none|4.020|USD|approved|pending|cash|%s|||1.235|KWD|0.3070000000|", ids[1], location),
		fmt.Sprintf("%d|pos_register_entry|none|20.000|EUR|pending|pending|cash|%s|||20.000|EUR||", ids[2], location),
	)
}

// A category the business does not have never reaches its books, and never
// holds up an entry whose cash has already left the drawer: it waited offline
// while Finance deleted the category.
func TestAnExpenseKeepsOnlyItsOwnBusinesssCategory(t *testing.T) {
	f := newTillExpenses(t)
	theirs, deleted := f.category(t, f.b, "Theirs"), f.category(t, f.a, "Deleted")
	if _, err := f.db.Exec(`DELETE FROM finance_expense_categories WHERE id = ?`, deleted); err != nil {
		t.Fatal(err)
	}
	ctx := registerCtx(f.a, "pos:register:use")

	for name, category := range map[string]int64{"another business's": theirs, "deleted": deleted, "negative": -1} {
		res, err := f.api.CreateRegisterEntry(ctx, expenseRequest(f.a, "USD", 5, category))
		if err != nil {
			t.Errorf("%s category: %v", name, err)
			continue
		}
		if res.GetEntry().CategoryId != nil {
			t.Errorf("%s category: the entry kept %d", name, res.GetEntry().GetCategoryId())
		}
	}
	rows := f.rows(t, f.a.businessID)
	if len(rows) != 3 {
		t.Fatalf("expenses %v, want 3", rows)
	}
	for _, row := range rows {
		if !strings.Contains(row, "|pos_register_entry|none|5.000|") || strings.Contains(row, "Theirs") {
			t.Errorf("expense %s, want no category", row)
		}
	}
}

func TestOnlyAnExpenseCarriesACategory(t *testing.T) {
	f := newTillExpenses(t)
	req := expenseRequest(f.a, "USD", 5, f.category(t, f.a, "Mine"))
	kind := "cash_out"
	req.Type = &kind
	if _, err := f.api.CreateRegisterEntry(registerCtx(f.a, "pos:register:use"), req); cashStatus(err) != http.StatusBadRequest {
		t.Fatalf("error = %v, want 400", err)
	}
	if n := countEntries(t, f.db, f.a.businessID, req.GetClientEntryId()); n != 0 {
		t.Fatalf("%d entries kept", n)
	}
}

// Without the Register there is no fact and no expense, so the till is told,
// and nothing is recorded that Finance would never see. An expense stored
// before the flag went off still answers its retry.
func TestAnExpenseIsRefusedWithoutTheRegister(t *testing.T) {
	f := newTillExpenses(t)
	ctx := registerCtx(f.a, "pos:register:use")
	stored := expenseRequest(f.a, "USD", 5, 0)
	if _, err := f.api.CreateRegisterEntry(ctx, stored); err != nil {
		t.Fatal(err)
	}
	f.service.SetFinancePosting(postingFor(f.b.businessID))
	refused := expenseRequest(f.a, "USD", 5, 0)
	if _, err := f.api.CreateRegisterEntry(ctx, refused); cashStatus(err) != http.StatusConflict {
		t.Fatalf("flag off: error = %v, want 409", err)
	}
	if n := countEntries(t, f.db, f.a.businessID, refused.GetClientEntryId()); n != 0 {
		t.Fatalf("%d entries kept", n)
	}
	if _, err := f.api.CreateRegisterEntry(ctx, stored); err != nil {
		t.Fatalf("retry of a stored expense: %v", err)
	}
}

// brokenExpenses is Finance failing after it checked the category.
type brokenExpenses struct{ *expenses.Module }

func (brokenExpenses) RecordRegisterExpense(context.Context, int64, int64, poscontract.RecordedRegisterEntry) error {
	return errors.New("finance is down")
}

// The cash has left the drawer, so a failing Finance never refuses the entry:
// its fact makes the expense. A category deleted in between is left out.
func TestTheFactMakesTheExpenseTheTillCouldNot(t *testing.T) {
	f := newTillExpenses(t)
	f.service.SetRegisterExpenses(brokenExpenses{f.expenses})
	ctx := registerCtx(f.a, "pos:register:use")
	kept, deleted := f.category(t, f.a, "Kept"), f.category(t, f.a, "Deleted")
	var ids []int64
	for _, category := range []int64{kept, deleted} {
		res, err := f.api.CreateRegisterEntry(ctx, expenseRequest(f.a, "USD", 7, category))
		if err != nil {
			t.Fatalf("expense: %v", err)
		}
		ids = append(ids, res.GetEntry().GetId())
	}
	if rows := f.rows(t, f.a.businessID); len(rows) != 0 {
		t.Fatalf("expenses before the fact: %v", rows)
	}
	if _, err := f.db.Exec(`DELETE FROM finance_expense_categories WHERE id = ?`, deleted); err != nil {
		t.Fatal(err)
	}
	f.dispatch(t, f.expenses)
	rows := f.rows(t, f.a.businessID)
	if len(rows) != 2 || !strings.HasPrefix(rows[0], fmt.Sprintf("%d|pos_register_entry|%d|7.000|", ids[0], kept)) || !strings.Contains(rows[0], "|Kept|") ||
		!strings.HasPrefix(rows[1], fmt.Sprintf("%d|pos_register_entry|none|7.000|", ids[1])) {
		t.Fatalf("expenses after the fact: %v", rows)
	}
}

// A photo taken at the till reaches the expense when it uploads, even when
// the first try stored it and then could not reach Finance.
func TestAReceiptPhotoSentLaterReachesTheExpense(t *testing.T) {
	f := newTillExpenses(t)
	f.api.ReceiptLinks = fakeReceiptLinks{f.a.businessID: {receiptLink(3): true}}
	ctx := registerCtx(f.a, "pos:register:use")
	res, err := f.api.CreateRegisterEntry(ctx, expenseRequest(f.a, "USD", 9, 0))
	if err != nil {
		t.Fatal(err)
	}
	id, branch, link := res.GetEntry().GetId(), f.a.branchID, receiptLink(3)
	attach := func() error {
		_, err := f.api.AttachRegisterReceipt(ctx, &poscashv1.AttachRegisterReceiptRequest{Id: &id, BranchId: &branch, AttachmentUrl: &link})
		return err
	}
	f.service.SetRegisterExpenses(brokenExpenses{f.expenses})
	if err := attach(); cashStatus(err) != http.StatusInternalServerError {
		t.Fatalf("with Finance down: error = %v, want 500 for the till to retry", err)
	}
	f.service.SetRegisterExpenses(f.expenses)
	if err := attach(); err != nil {
		t.Fatalf("retry: %v", err)
	}
	rows := f.rows(t, f.a.businessID)
	if len(rows) != 1 || !strings.HasSuffix(rows[0], "|"+link) {
		t.Fatalf("expense %v, want the photo %s", rows, link)
	}
}

// The till can also send the photo by repeating the entry. A repeat that
// stored it and then could not reach Finance is finished by the next one, in
// the expense and in the History. Another photo never replaces it.
func TestAReceiptPhotoOnARepeatedExpenseReachesTheExpense(t *testing.T) {
	f := newTillExpenses(t)
	f.api.ReceiptLinks = fakeReceiptLinks{f.a.businessID: {receiptLink(4): true, receiptLink(5): true}}
	history := &memoryHistory{}
	f.api.History = history
	ctx := registerCtx(f.a, "pos:register:use")
	req := expenseRequest(f.a, "USD", 9, 0)
	send := func() error {
		_, err := f.api.CreateRegisterEntry(ctx, req)
		return err
	}
	if err := send(); err != nil {
		t.Fatal(err)
	}
	link, other := receiptLink(4), receiptLink(5)
	req.AttachmentUrl = &link
	f.service.SetRegisterExpenses(brokenExpenses{f.expenses})
	if err := send(); cashStatus(err) != http.StatusInternalServerError {
		t.Fatalf("with Finance down: error = %v, want 500 for the till to retry", err)
	}
	f.service.SetRegisterExpenses(f.expenses)
	for _, photo := range []*string{&link, &link, &other} {
		req.AttachmentUrl = photo
		if err := send(); err != nil {
			t.Fatalf("repeat with %s: %v", *photo, err)
		}
	}
	rows := f.rows(t, f.a.businessID)
	if len(rows) != 1 || !strings.HasSuffix(rows[0], "|"+link) {
		t.Fatalf("expense %v, want the photo %s", rows, link)
	}
	photoLines := 0
	for _, line := range history.lines {
		if line.Action == poshistory.ActionRegisterReceiptAdded {
			photoLines++
		}
	}
	if photoLines != 1 {
		t.Fatalf("%d History lines for the photo, want 1", photoLines)
	}
}

// Every other entry passes the expenses module by: a plain cash out is not a
// Finance expense, and its fact is delivered rather than refused and retried.
func TestAPlainCashOutMakesNoFinanceExpense(t *testing.T) {
	f := newTillExpenses(t)
	if _, err := f.api.CreateRegisterEntry(registerCtx(f.a, "pos:register:use"), entryIn(f.a, "USD", 4, "")); err != nil {
		t.Fatal(err)
	}
	f.dispatch(t, f.expenses)
	if rows := f.rows(t, f.a.businessID); len(rows) != 0 {
		t.Fatalf("expenses %v", rows)
	}
}
