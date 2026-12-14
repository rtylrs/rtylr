package api

import (
	"context"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"

	"github.com/google/uuid"

	"github.com/voxire/onion/internal/platform/cdn"
	"github.com/voxire/onion/internal/testutil"
	financeexpensesv1 "github.com/voxire/voxie/gen/go/finance/expenses/v1"
)

func TestExpenseReceipt_SignedDeliveryAndTenantIsolation(t *testing.T) {
	db := testutil.OpenDB(t)
	api, ctx := expenseCategoriesAPI(t, db)
	const cdnBase = "https://api.voxire.com"
	const signingSecret = "test-signing-secret"
	const otherBusinessID int64 = 907299

	api.FileLinks = cdn.NewFileURLs(db, cdnBase).WithSigningSecret(signingSecret)

	mineUUID := uuid.NewString()
	theirsUUID := uuid.NewString()
	for _, f := range []struct {
		id  string
		biz int64
	}{{mineUUID, expenseCategoriesBusinessID}, {theirsUUID, otherBusinessID}} {
		if _, err := db.ExecContext(context.Background(),
			`INSERT INTO cdn_files (file_uuid, business_id, is_public, storage_key, mime_type, size, original_filename)
			 VALUES (?, ?, FALSE, ?, 'image/png', 42, 'receipt.png')`,
			f.id, f.biz, "originals/"+f.id+".png",
		); err != nil {
			t.Fatalf("seed cdn_files: %v", err)
		}
		id := f.id
		t.Cleanup(func() {
			_, _ = db.ExecContext(context.Background(), `DELETE FROM cdn_files WHERE file_uuid = ?`, id)
		})
	}

	bareMine := cdnBase + "/files/" + mineUUID
	bareTheirs := cdnBase + "/files/" + theirsUUID

	// Business A cannot save Business B's CDN file on an expense.
	if _, err := api.CreateExpense(ctx, &financeexpensesv1.CreateExpenseRequest{
		Amount:      9.99,
		Currency:    "USD",
		Description: "Foreign receipt",
		ExpenseDate: "2026-12-14",
		ReceiptUrl:  bareTheirs,
	}); err == nil {
		t.Fatal("CreateExpense accepted another business's CDN receipt URL")
	} else {
		wantStatus(t, err, http.StatusBadRequest)
	}

	// Simulate an expense already stored before the fix with a bare CDN URL.
	created, err := api.CreateExpense(ctx, &financeexpensesv1.CreateExpenseRequest{
		Amount:      12.50,
		Currency:    "USD",
		Description: "Coffee beans",
		ExpenseDate: "2026-12-14",
		ReceiptUrl:  bareMine,
	})
	if err != nil {
		t.Fatalf("CreateExpense: %v", err)
	}

	got, err := api.GetExpense(ctx, &financeexpensesv1.GetExpenseRequest{Id: created.GetExpenseId()})
	if err != nil {
		t.Fatalf("GetExpense: %v", err)
	}
	signedURL := got.GetExpense().GetReceiptUrl()
	if !strings.HasPrefix(signedURL, bareMine+"?") || !strings.Contains(signedURL, "sig=") || !strings.Contains(signedURL, "expires=") {
		t.Fatalf("GetExpense receipt_url = %q, want signed URL under %s", signedURL, bareMine)
	}

	// ListExpenses returns the same signed delivery link.
	listed, err := api.ListExpenses(ctx, &financeexpensesv1.ListExpensesRequest{})
	if err != nil {
		t.Fatalf("ListExpenses: %v", err)
	}
	foundListed := false
	for _, exp := range listed.GetExpenses() {
		if exp.GetId() == created.GetExpenseId() {
			foundListed = true
			if exp.GetReceiptUrl() != signedURL {
				t.Fatalf("ListExpenses receipt_url = %q, want %q", exp.GetReceiptUrl(), signedURL)
			}
		}
	}
	if !foundListed {
		t.Fatalf("created expense %d not found in ListExpenses", created.GetExpenseId())
	}

	// The signed link opens cleanly on the CDN, while the bare link returns 404.
	mux := http.NewServeMux()
	cdn.New(db, nil, cdnBase, 0, "", signingSecret).RegisterRoutes(mux)

	bareRec := httptest.NewRecorder()
	mux.ServeHTTP(bareRec, httptest.NewRequest(http.MethodGet, bareMine, nil))
	if bareRec.Code != http.StatusNotFound {
		t.Fatalf("GET bare URL = %d, want 404", bareRec.Code)
	}

	signedRec := httptest.NewRecorder()
	mux.ServeHTTP(signedRec, httptest.NewRequest(http.MethodHead, signedURL, nil))
	if signedRec.Code != http.StatusOK {
		t.Fatalf("HEAD signed URL = %d %q, want 200", signedRec.Code, signedRec.Body.String())
	}

	// Updating the expense by echoing back the signed URL persists only the canonical bare URL.
	if _, err := api.UpdateExpense(ctx, &financeexpensesv1.UpdateExpenseRequest{
		Id: created.GetExpenseId(),
		Body: &financeexpensesv1.UpdateExpenseBody{
			Amount:      15.00,
			Currency:    "USD",
			Description: "Coffee beans updated",
			ExpenseDate: "2026-12-14",
			ReceiptUrl:  signedURL,
		},
	}); err != nil {
		t.Fatalf("UpdateExpense with signed URL: %v", err)
	}

	var storedURL string
	if err := db.QueryRowContext(context.Background(), `SELECT receipt_url FROM finance_expenses WHERE id = ?`, created.GetExpenseId()).Scan(&storedURL); err != nil {
		t.Fatalf("query stored receipt_url: %v", err)
	}
	if storedURL != bareMine {
		t.Fatalf("stored receipt_url = %q, want canonical %q", storedURL, bareMine)
	}
}
