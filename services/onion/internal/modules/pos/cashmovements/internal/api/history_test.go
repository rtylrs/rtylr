package api

import (
	"context"
	"errors"
	"fmt"
	"net/http"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/application"
	"github.com/voxire/onion/internal/modules/pos/cashmovements/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/poshistory"
	"github.com/voxire/onion/internal/testutil"
	poscashv1 "github.com/voxire/voxie/gen/go/pos/cash/v1"
)

func historyOf(t *testing.T, f operatorFixture) *memoryHistory {
	t.Helper()
	history, ok := f.api.History.(*memoryHistory)
	if !ok {
		t.Fatalf("fixture history is %T", f.api.History)
	}
	return history
}

// TestRegisterEntryLandsInHistory: a new entry writes one History line naming
// the PIN employee, the device login, the till and the session, with the
// entry as it was stored. A retry of the same entry adds no second line.
func TestRegisterEntryLandsInHistory(t *testing.T) {
	f := newOperatorFixture(t, time.Now())
	history := historyOf(t, f)
	token := f.token(t, f.cashier())
	ctx := registerCtx(f.tenant, "pos:cash:view")
	req := entryRequest(f.tenant, fmt.Sprintf("hist-%d", time.Now().UnixNano()), "cash_out", 12.5)
	req.OperatorToken = &token

	created, err := f.api.CreateRegisterEntry(ctx, req)
	if err != nil {
		t.Fatalf("create: %v", err)
	}
	if _, err := f.api.CreateRegisterEntry(ctx, req); err != nil {
		t.Fatalf("retry: %v", err)
	}
	lines := history.forEntity(f.tenant.businessID, created.GetEntry().GetId())
	if len(lines) != 1 {
		t.Fatalf("%d History lines, want 1: %+v", len(lines), lines)
	}
	line := lines[0]
	if line.Action != poshistory.ActionRegisterEntryRecorded || line.EntityType != poshistory.EntityRegisterEntry {
		t.Fatalf("line is %s on %s", line.Action, line.EntityType)
	}
	if line.BranchID != f.tenant.branchID || line.SessionID == nil || *line.SessionID != f.tenant.sessionID {
		t.Fatalf("line at branch %d session %v, want %d %d", line.BranchID, line.SessionID, f.tenant.branchID, f.tenant.sessionID)
	}
	if line.EmployeeID != cashierUserID || line.PosUserID == nil || *line.PosUserID != cashierPOS || line.RecordedByUserID != f.tenant.userID {
		t.Fatalf("line names employee %d pos user %v device %d, want %d %d %d",
			line.EmployeeID, line.PosUserID, line.RecordedByUserID, cashierUserID, cashierPOS, f.tenant.userID)
	}
	if line.Before != nil {
		t.Fatalf("a new entry has a before state: %+v", line.Before)
	}
	after, ok := line.After.(entryState)
	if !ok || after.Amount != "12.50" || after.Type != "cash_out" || after.Currency != "USD" {
		t.Fatalf("after state = %+v, want the stored 12.50 USD cash_out", line.After)
	}
}

// TestReceiptPhotoLandsInHistory: attaching a photo later writes one line
// with the entry before and after, naming who attached it. A retry adds
// nothing, and a refused attach writes nothing.
func TestReceiptPhotoLandsInHistory(t *testing.T) {
	f := newOperatorFixture(t, time.Now())
	history := historyOf(t, f)
	f.api.ReceiptLinks = fakeReceiptLinks{f.tenant.businessID: {receiptLink(7): true, receiptLink(8): true}}
	token := f.token(t, f.cashier())
	ctx := registerCtx(f.tenant, "pos:cash:view")
	req := entryRequest(f.tenant, fmt.Sprintf("hist-photo-%d", time.Now().UnixNano()), "cash_out", 3)
	req.OperatorToken = &token
	created, err := f.api.CreateRegisterEntry(ctx, req)
	if err != nil {
		t.Fatal(err)
	}
	id := created.GetEntry().GetId()
	attach := func(link string) error {
		_, err := f.api.AttachRegisterReceipt(ctx, &poscashv1.AttachRegisterReceiptRequest{
			Id: &id, BranchId: &f.tenant.branchID, AttachmentUrl: &link, OperatorToken: &token,
		})
		return err
	}
	if err := attach(receiptLink(7)); err != nil {
		t.Fatalf("attach: %v", err)
	}
	if err := attach(receiptLink(7)); err != nil {
		t.Fatalf("retry: %v", err)
	}
	if err := attach(receiptLink(8)); cashStatus(err) != http.StatusConflict {
		t.Fatalf("a second photo: error = %v, want 409", err)
	}
	lines := history.forEntity(f.tenant.businessID, id)
	if len(lines) != 2 {
		t.Fatalf("%d History lines, want the entry and the photo: %+v", len(lines), lines)
	}
	photo := lines[1]
	if photo.Action != poshistory.ActionRegisterReceiptAdded || photo.EmployeeID != cashierUserID {
		t.Fatalf("photo line = %s by %d", photo.Action, photo.EmployeeID)
	}
	before, beforeOK := photo.Before.(entryState)
	after, afterOK := photo.After.(entryState)
	if !beforeOK || !afterOK || before.AttachmentURL != nil || after.AttachmentURL == nil || *after.AttachmentURL != receiptLink(7) {
		t.Fatalf("photo line before %+v after %+v, want no photo then the first", photo.Before, photo.After)
	}
}

// TestRetriedCreateWithAPhotoLandsInHistory: a retry that fills the missing
// photo records the photo as its own line.
func TestRetriedCreateWithAPhotoLandsInHistory(t *testing.T) {
	f := newOperatorFixture(t, time.Now())
	history := historyOf(t, f)
	f.api.ReceiptLinks = fakeReceiptLinks{f.tenant.businessID: {receiptLink(9): true}}
	token := f.token(t, f.cashier())
	ctx := registerCtx(f.tenant, "pos:cash:view")
	req := entryRequest(f.tenant, fmt.Sprintf("hist-retry-%d", time.Now().UnixNano()), "cash_out", 4)
	req.OperatorToken = &token
	created, err := f.api.CreateRegisterEntry(ctx, req)
	if err != nil {
		t.Fatal(err)
	}
	link := receiptLink(9)
	req.AttachmentUrl = &link
	if _, err := f.api.CreateRegisterEntry(ctx, req); err != nil {
		t.Fatalf("retry with the photo: %v", err)
	}
	lines := history.forEntity(f.tenant.businessID, created.GetEntry().GetId())
	if len(lines) != 2 || lines[1].Action != poshistory.ActionRegisterReceiptAdded {
		t.Fatalf("lines = %+v, want the entry then the photo", lines)
	}
}

// TestRetryOfAnEntryWithItsPhotoAddsNoLine: an entry recorded with its photo
// and synced again with the same photo has one line; the retry attached
// nothing.
func TestRetryOfAnEntryWithItsPhotoAddsNoLine(t *testing.T) {
	f := newOperatorFixture(t, time.Now())
	history := historyOf(t, f)
	f.api.ReceiptLinks = fakeReceiptLinks{f.tenant.businessID: {receiptLink(10): true}}
	token := f.token(t, f.cashier())
	ctx := registerCtx(f.tenant, "pos:cash:view")
	link := receiptLink(10)
	req := entryRequest(f.tenant, fmt.Sprintf("hist-same-%d", time.Now().UnixNano()), "cash_out", 4)
	req.OperatorToken = &token
	req.AttachmentUrl = &link
	created, err := f.api.CreateRegisterEntry(ctx, req)
	if err != nil {
		t.Fatal(err)
	}
	if _, err := f.api.CreateRegisterEntry(ctx, req); err != nil {
		t.Fatalf("retry: %v", err)
	}
	if lines := history.forEntity(f.tenant.businessID, created.GetEntry().GetId()); len(lines) != 1 {
		t.Fatalf("lines = %+v, want only the entry", lines)
	}
}

// TestPhotoLineSurvivesAFailedWrite: a retry fills the photo slot but the
// photo's line cannot be written; the next retry finds the photo already
// there and still writes the line, once.
func TestPhotoLineSurvivesAFailedWrite(t *testing.T) {
	f := newOperatorFixture(t, time.Now())
	history := historyOf(t, f)
	f.api.ReceiptLinks = fakeReceiptLinks{f.tenant.businessID: {receiptLink(11): true}}
	token := f.token(t, f.cashier())
	ctx := registerCtx(f.tenant, "pos:cash:view")
	req := entryRequest(f.tenant, fmt.Sprintf("hist-partial-%d", time.Now().UnixNano()), "cash_out", 4)
	req.OperatorToken = &token
	created, err := f.api.CreateRegisterEntry(ctx, req)
	if err != nil {
		t.Fatal(err)
	}
	link := receiptLink(11)
	req.AttachmentUrl = &link
	history.failOn = func(e poshistory.Event) error {
		if e.Action == poshistory.ActionRegisterReceiptAdded {
			return errors.New("history store unavailable")
		}
		return nil
	}
	if _, err := f.api.CreateRegisterEntry(ctx, req); cashStatus(err) != http.StatusInternalServerError {
		t.Fatalf("retry while the photo line fails: error = %v, want 500", err)
	}
	history.failOn = nil
	for range 2 {
		if _, err := f.api.CreateRegisterEntry(ctx, req); err != nil {
			t.Fatalf("next retry: %v", err)
		}
	}
	lines := history.forEntity(f.tenant.businessID, created.GetEntry().GetId())
	if len(lines) != 2 || lines[1].Action != poshistory.ActionRegisterReceiptAdded {
		t.Fatalf("lines = %+v, want the entry then one photo line", lines)
	}
	first, ok := lines[0].After.(entryState)
	if !ok || first.AttachmentURL != nil {
		t.Fatalf("the entry's line = %+v, want it as stored, without the photo", lines[0].After)
	}
}

// TestEntryLineShowsTheEntryAsFirstStored: the first attempt's line could
// not be written; the retry that brings the photo writes the entry's line
// without it, then the photo's line.
func TestEntryLineShowsTheEntryAsFirstStored(t *testing.T) {
	f := newOperatorFixture(t, time.Now())
	history := historyOf(t, f)
	f.api.ReceiptLinks = fakeReceiptLinks{f.tenant.businessID: {receiptLink(12): true}}
	token := f.token(t, f.cashier())
	ctx := registerCtx(f.tenant, "pos:cash:view")
	req := entryRequest(f.tenant, fmt.Sprintf("hist-first-%d", time.Now().UnixNano()), "cash_out", 4)
	req.OperatorToken = &token
	history.fail = errors.New("history store unavailable")
	if _, err := f.api.CreateRegisterEntry(ctx, req); cashStatus(err) != http.StatusInternalServerError {
		t.Fatalf("first attempt: error = %v, want 500", err)
	}
	history.fail = nil
	link := receiptLink(12)
	req.AttachmentUrl = &link
	retried, err := f.api.CreateRegisterEntry(ctx, req)
	if err != nil {
		t.Fatalf("retry with the photo: %v", err)
	}
	lines := history.forEntity(f.tenant.businessID, retried.GetEntry().GetId())
	if len(lines) != 2 || lines[0].Action != poshistory.ActionRegisterEntryRecorded || lines[1].Action != poshistory.ActionRegisterReceiptAdded {
		t.Fatalf("lines = %+v, want the entry then the photo", lines)
	}
	if first, ok := lines[0].After.(entryState); !ok || first.AttachmentURL != nil {
		t.Fatalf("the entry's line = %+v, want it without the photo", lines[0].After)
	}
}

// TestRegisterWritesNeedHistory: a server that cannot record History refuses
// Register writes, so nothing reaches the books without its line.
func TestRegisterWritesNeedHistory(t *testing.T) {
	f := newOperatorFixture(t, time.Now())
	f.api.History = nil
	token := f.token(t, f.cashier())
	ctx := registerCtx(f.tenant, "pos:cash:view")
	clientEntryID := fmt.Sprintf("hist-none-%d", time.Now().UnixNano())
	req := entryRequest(f.tenant, clientEntryID, "cash_out", 5)
	req.OperatorToken = &token
	if _, err := f.api.CreateRegisterEntry(ctx, req); cashStatus(err) != http.StatusServiceUnavailable {
		t.Fatalf("create with no History: error = %v, want 503", err)
	}
	if n := countEntries(t, testutil.OpenDB(t), f.tenant.businessID, clientEntryID); n != 0 {
		t.Fatalf("%d entries stored with no History, want 0", n)
	}
	id, link := int64(1), receiptLink(1)
	if _, err := f.api.AttachRegisterReceipt(ctx, &poscashv1.AttachRegisterReceiptRequest{
		Id: &id, BranchId: &f.tenant.branchID, AttachmentUrl: &link, OperatorToken: &token,
	}); cashStatus(err) != http.StatusServiceUnavailable {
		t.Fatalf("attach with no History: error = %v, want 503", err)
	}
}

// TestHistoryFailureIsRetried: when the line cannot be written the request
// fails, and the till's retry writes it once.
func TestHistoryFailureIsRetried(t *testing.T) {
	f := newOperatorFixture(t, time.Now())
	history := historyOf(t, f)
	token := f.token(t, f.cashier())
	ctx := registerCtx(f.tenant, "pos:cash:view")
	clientEntryID := fmt.Sprintf("hist-fail-%d", time.Now().UnixNano())
	req := entryRequest(f.tenant, clientEntryID, "cash_out", 6)
	req.OperatorToken = &token

	history.fail = errors.New("history store unavailable")
	if _, err := f.api.CreateRegisterEntry(ctx, req); cashStatus(err) != http.StatusInternalServerError {
		t.Fatalf("create while History fails: error = %v, want 500", err)
	}
	history.fail = nil
	retried, err := f.api.CreateRegisterEntry(ctx, req)
	if err != nil || !retried.GetDuplicate() {
		t.Fatalf("retry = %+v, %v; want the stored entry", retried, err)
	}
	if lines := history.forEntity(f.tenant.businessID, retried.GetEntry().GetId()); len(lines) != 1 {
		t.Fatalf("%d History lines after the retry, want 1", len(lines))
	}
	if n := countEntries(t, testutil.OpenDB(t), f.tenant.businessID, clientEntryID); n != 1 {
		t.Fatalf("%d entries, want 1", n)
	}
}

// TestHistoryLinesStayWithTheirBusiness: each business's entries are recorded
// under that business only, even for the same client entry id.
func TestHistoryLinesStayWithTheirBusiness(t *testing.T) {
	f := newOperatorFixture(t, time.Now())
	history := historyOf(t, f)
	db := testutil.OpenDB(t)
	other := seedRegisterTenant(t, db, 991216, "USD")
	otherAPI := NewCashAPI(application.NewService(context.Background(), infrastructure.NewRepository(db, usdBase)))
	otherAPI.History = history

	clientEntryID := fmt.Sprintf("hist-two-%d", time.Now().UnixNano())
	token := f.token(t, f.cashier())
	mine := entryRequest(f.tenant, clientEntryID, "cash_out", 7)
	mine.OperatorToken = &token
	a, err := f.api.CreateRegisterEntry(registerCtx(f.tenant, "pos:cash:view"), mine)
	if err != nil {
		t.Fatal(err)
	}
	b, err := otherAPI.CreateRegisterEntry(registerCtx(other, "pos:register:use"), entryRequest(other, clientEntryID, "cash_out", 8))
	if err != nil {
		t.Fatal(err)
	}
	aLines := history.forEntity(f.tenant.businessID, a.GetEntry().GetId())
	bLines := history.forEntity(other.businessID, b.GetEntry().GetId())
	if len(aLines) != 1 || len(bLines) != 1 {
		t.Fatalf("lines A %d B %d, want one each", len(aLines), len(bLines))
	}
	if aLines[0].BranchID != f.tenant.branchID || bLines[0].BranchID != other.branchID {
		t.Fatalf("lines at branches %d and %d, want %d and %d", aLines[0].BranchID, bLines[0].BranchID, f.tenant.branchID, other.branchID)
	}
	if got := history.forEntity(other.businessID, a.GetEntry().GetId()); len(got) != 0 {
		t.Fatalf("business B holds a line about A's entry: %+v", got)
	}
}
