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
	"github.com/voxire/onion/internal/testutil"
	poscashv1 "github.com/voxire/voxie/gen/go/pos/cash/v1"
)

// fakeReceiptLinks stands in for the CDN: the links each business uploaded.
type fakeReceiptLinks map[int64]map[string]bool

func (f fakeReceiptLinks) BelongsTo(_ context.Context, businessID int64, rawURL string) (bool, error) {
	return f[businessID][rawURL], nil
}

// failingReceiptLinks is a link check that cannot reach the CDN's records.
type failingReceiptLinks struct{}

func (failingReceiptLinks) BelongsTo(context.Context, int64, string) (bool, error) {
	return false, errors.New("cdn records unavailable")
}

func receiptLink(n int) string { return fmt.Sprintf("https://cdn.example.test/files/receipt-%d", n) }

// TestRegisterEntryCarriesItsReceiptPhoto records an entry with a photo the
// business uploaded, and refuses one it did not.
func TestRegisterEntryCarriesItsReceiptPhoto(t *testing.T) {
	f := newOperatorFixture(t, time.Now())
	other := seedRegisterTenant(t, testutil.OpenDB(t), 991214, "USD")
	f.api.ReceiptLinks = fakeReceiptLinks{f.tenant.businessID: {receiptLink(1): true}, other.businessID: {receiptLink(2): true}}
	token := f.token(t, f.cashier())
	ctx := registerCtx(f.tenant, "pos:cash:view")

	req := entryRequest(f.tenant, fmt.Sprintf("photo-%d", time.Now().UnixNano()), "cash_out", 8)
	req.OperatorToken = &token
	link := receiptLink(1)
	req.AttachmentUrl = &link
	created, err := f.api.CreateRegisterEntry(ctx, req)
	if err != nil {
		t.Fatalf("create with this business's photo: %v", err)
	}
	if got := created.GetEntry().GetAttachmentUrl(); got != link {
		t.Fatalf("attachment_url = %q, want %q", got, link)
	}

	for _, tc := range []struct {
		name string
		link string
	}{{"another business's upload", receiptLink(2)}, {"an outside link", "https://elsewhere.example.test/r.jpg"}} {
		t.Run(tc.name, func(t *testing.T) {
			clientEntryID := fmt.Sprintf("photo-%d", time.Now().UnixNano())
			req := entryRequest(f.tenant, clientEntryID, "cash_out", 8)
			req.OperatorToken = &token
			req.AttachmentUrl = &tc.link
			if _, err := f.api.CreateRegisterEntry(ctx, req); cashStatus(err) != http.StatusBadRequest {
				t.Fatalf("error = %v, want 400", err)
			}
			if n := countEntries(t, testutil.OpenDB(t), f.tenant.businessID, clientEntryID); n != 0 {
				t.Fatalf("%d entries recorded, want 0", n)
			}
		})
	}

	// A server that cannot check the link asks the till to retry, so the
	// photo is kept rather than dropped as rejected.
	for _, tc := range []struct {
		name  string
		links ReceiptLinks
		want  int
	}{{"no link check wired", nil, http.StatusServiceUnavailable}, {"the link check failing", failingReceiptLinks{}, http.StatusInternalServerError}} {
		t.Run(tc.name, func(t *testing.T) {
			f.api.ReceiptLinks = tc.links
			req := entryRequest(f.tenant, fmt.Sprintf("photo-%d", time.Now().UnixNano()), "cash_out", 8)
			req.OperatorToken = &token
			req.AttachmentUrl = &link
			if _, err := f.api.CreateRegisterEntry(ctx, req); cashStatus(err) != tc.want {
				t.Fatalf("error = %v, want %d", err, tc.want)
			}
		})
	}
}

// TestRetriedCreateFillsTheMissingPhoto: the first attempt was recorded
// without a photo and the retry carries one, so the stored entry gets it; a
// retry with yet another photo keeps the first.
func TestRetriedCreateFillsTheMissingPhoto(t *testing.T) {
	f := newOperatorFixture(t, time.Now())
	f.api.ReceiptLinks = fakeReceiptLinks{f.tenant.businessID: {receiptLink(5): true, receiptLink(6): true}}
	token := f.token(t, f.cashier())
	ctx := registerCtx(f.tenant, "pos:cash:view")
	clientEntryID := fmt.Sprintf("retry-%d", time.Now().UnixNano())
	send := func(link string) *poscashv1.CreateRegisterEntryResponse {
		t.Helper()
		req := entryRequest(f.tenant, clientEntryID, "cash_out", 4)
		req.OperatorToken = &token
		if link != "" {
			req.AttachmentUrl = &link
		}
		res, err := f.api.CreateRegisterEntry(ctx, req)
		if err != nil {
			t.Fatalf("create: %v", err)
		}
		return res
	}
	first := send("")
	retried := send(receiptLink(5))
	if !retried.GetDuplicate() || retried.GetEntry().GetId() != first.GetEntry().GetId() || retried.GetEntry().GetAttachmentUrl() != receiptLink(5) {
		t.Fatalf("retry = %+v (duplicate %t), want entry %d with the photo", retried.GetEntry(), retried.GetDuplicate(), first.GetEntry().GetId())
	}
	again := send(receiptLink(6))
	if again.GetEntry().GetAttachmentUrl() != receiptLink(5) {
		t.Fatalf("a later retry replaced the photo with %q", again.GetEntry().GetAttachmentUrl())
	}
	if n := countEntries(t, testutil.OpenDB(t), f.tenant.businessID, clientEntryID); n != 1 {
		t.Fatalf("%d entries recorded, want 1", n)
	}
}

// TestAttachRegisterReceiptLater attaches the photo to an entry recorded
// without one, as after an offline sync: once, never over another photo, only
// at the entry's own till and business, and only with Use the Register.
func TestAttachRegisterReceiptLater(t *testing.T) {
	f := newOperatorFixture(t, time.Now())
	db := testutil.OpenDB(t)
	other := seedRegisterTenant(t, db, 991215, "USD")
	f.api.ReceiptLinks = fakeReceiptLinks{f.tenant.businessID: {receiptLink(3): true, receiptLink(4): true}}
	token := f.token(t, f.cashier())
	ctx := registerCtx(f.tenant, "pos:cash:view")

	req := entryRequest(f.tenant, fmt.Sprintf("later-%d", time.Now().UnixNano()), "cash_out", 5)
	req.OperatorToken = &token
	created, err := f.api.CreateRegisterEntry(ctx, req)
	if err != nil {
		t.Fatal(err)
	}
	entryID := created.GetEntry().GetId()
	attach := func(ctx context.Context, id, branch int64, link, token string) (*poscashv1.AttachRegisterReceiptResponse, error) {
		return f.api.AttachRegisterReceipt(ctx, &poscashv1.AttachRegisterReceiptRequest{Id: &id, BranchId: &branch, AttachmentUrl: &link, OperatorToken: &token})
	}

	got, err := attach(ctx, entryID, f.tenant.branchID, receiptLink(3), token)
	if err != nil || got.GetEntry().GetAttachmentUrl() != receiptLink(3) {
		t.Fatalf("attach = %+v, %v; want the photo attached", got.GetEntry(), err)
	}
	if _, err := attach(ctx, entryID, f.tenant.branchID, receiptLink(3), token); err != nil {
		t.Fatalf("retrying the same photo: %v, want success", err)
	}
	if _, err := attach(ctx, entryID, f.tenant.branchID, receiptLink(4), token); cashStatus(err) != http.StatusConflict {
		t.Fatalf("replacing the photo: error = %v, want 409", err)
	}

	viewer := f.cashier()
	viewer.UserID, viewer.POSUserID = viewerUserID, viewerPOS
	fresh, err := f.api.CreateRegisterEntry(ctx, func() *poscashv1.CreateRegisterEntryRequest {
		r := entryRequest(f.tenant, fmt.Sprintf("later-%d", time.Now().UnixNano()), "cash_in", 2)
		r.OperatorToken = &token
		return r
	}())
	if err != nil {
		t.Fatal(err)
	}
	if _, err := attach(ctx, fresh.GetEntry().GetId(), f.tenant.branchID, receiptLink(4), f.token(t, viewer)); cashStatus(err) != http.StatusForbidden {
		t.Fatalf("a POS Viewer's token: error = %v, want 403", err)
	}
	if _, err := attach(ctx, fresh.GetEntry().GetId(), f.tenant.branchID, "https://elsewhere.example.test/r.jpg", token); cashStatus(err) != http.StatusBadRequest {
		t.Fatalf("an outside link: error = %v, want 400", err)
	}
	f.api.ReceiptLinks = nil
	if _, err := attach(ctx, fresh.GetEntry().GetId(), f.tenant.branchID, receiptLink(4), token); cashStatus(err) != http.StatusServiceUnavailable {
		t.Fatalf("no link check wired: error = %v, want 503", err)
	}
	f.api.ReceiptLinks = fakeReceiptLinks{f.tenant.businessID: {receiptLink(3): true, receiptLink(4): true}}

	// Another business's entry and a legacy drop with no client entry id are
	// not this till's Register entries.
	otherAPI := NewCashAPI(application.NewService(context.Background(), infrastructure.NewRepository(db, usdBase)))
	otherAPI.History = &memoryHistory{}
	theirs, err := otherAPI.CreateRegisterEntry(registerCtx(other, "pos:register:use"), entryRequest(other, fmt.Sprintf("later-%d", time.Now().UnixNano()), "cash_in", 3))
	if err != nil {
		t.Fatal(err)
	}
	if _, err := attach(ctx, theirs.GetEntry().GetId(), f.tenant.branchID, receiptLink(4), token); cashStatus(err) != http.StatusNotFound {
		t.Fatalf("another business's entry: error = %v, want 404", err)
	}
	var theirURL *string
	if err := db.QueryRow(`SELECT attachment_url FROM pos_cash_movements WHERE id = ?`, theirs.GetEntry().GetId()).Scan(&theirURL); err != nil || theirURL != nil {
		t.Fatalf("another business's entry attachment = %v (err %v), want untouched", theirURL, err)
	}
	// The business filter holds on its own: a row of another business that
	// claims this till's id is still not this business's entry.
	res, err := db.Exec(`INSERT INTO pos_cash_movements (business_id, branch_id, session_id, employee_id, client_entry_id, type, amount, currency, payment_method, review_status) VALUES (?, ?, ?, ?, ?, 'cash_in', 1.00, 'USD', 'cash', 'pending')`,
		other.businessID, f.tenant.branchID, f.tenant.sessionID, other.userID, fmt.Sprintf("forged-%d", time.Now().UnixNano()))
	if err != nil {
		t.Fatal(err)
	}
	forged, _ := res.LastInsertId()
	if _, err := attach(ctx, forged, f.tenant.branchID, receiptLink(4), token); cashStatus(err) != http.StatusNotFound {
		t.Fatalf("another business's row at this till's id: error = %v, want 404", err)
	}
	if err := db.QueryRow(`SELECT attachment_url FROM pos_cash_movements WHERE id = ?`, forged).Scan(&theirURL); err != nil || theirURL != nil {
		t.Fatalf("another business's row attachment = %v (err %v), want untouched", theirURL, err)
	}

	// The same business's other till cannot attach to this till's entry,
	// even for a device that may use the Register at both.
	secondTill := seedRegisterTenant(t, db, f.tenant.businessID, "USD")
	bothTills := alsoScopedTo(registerCtx(f.tenant, "pos:register:use"), secondTill.branchID)
	if _, err := attach(bothTills, fresh.GetEntry().GetId(), secondTill.branchID, receiptLink(4), ""); cashStatus(err) != http.StatusNotFound {
		t.Fatalf("this business's other till: error = %v, want 404", err)
	}

	res, err = db.Exec(`INSERT INTO pos_cash_movements (business_id, branch_id, session_id, employee_id, type, amount, currency, payment_method, review_status) VALUES (?, ?, ?, ?, 'drop', 1.00, 'USD', 'cash', 'none')`,
		f.tenant.businessID, f.tenant.branchID, f.tenant.sessionID, f.tenant.userID)
	if err != nil {
		t.Fatal(err)
	}
	legacy, _ := res.LastInsertId()
	if _, err := attach(ctx, legacy, f.tenant.branchID, receiptLink(4), token); cashStatus(err) != http.StatusNotFound {
		t.Fatalf("a legacy drop: error = %v, want 404", err)
	}
}
