package api

import (
	"context"
	"fmt"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"time"

	"github.com/google/uuid"

	"github.com/voxire/onion/internal/platform/cdn"
	"github.com/voxire/onion/internal/testutil"
	poscashv1 "github.com/voxire/voxie/gen/go/pos/cash/v1"
)

func TestRegisterReceiptLinksAreSignedOnReadAndCanonicalInDB(t *testing.T) {
	f := newOperatorFixture(t, time.Now())
	db := testutil.OpenDB(t)
	const cdnBase = "https://api.voxire.com"
	const secret = "pos-receipt-signing-secret"

	fileUUID := uuid.NewString()
	if _, err := db.ExecContext(context.Background(),
		`INSERT INTO cdn_files (file_uuid, business_id, is_public, storage_key, mime_type, size, original_filename)
		 VALUES (?, ?, FALSE, ?, 'image/jpeg', 50, 'receipt.jpg')`,
		fileUUID, f.tenant.businessID, "originals/"+fileUUID+".jpg",
	); err != nil {
		t.Fatalf("seed cdn_files: %v", err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(context.Background(), `DELETE FROM cdn_files WHERE file_uuid = ?`, fileUUID)
	})

	f.api.ReceiptLinks = cdn.NewFileURLs(db, cdnBase).WithSigningSecret(secret)
	token := f.token(t, f.cashier())
	ctx := registerCtx(f.tenant, "pos:cash:view")
	bare := cdnBase + "/files/" + fileUUID

	req := entryRequest(f.tenant, fmt.Sprintf("signed-photo-%d", time.Now().UnixNano()), "cash_out", 12)
	req.OperatorToken = &token
	req.AttachmentUrl = &bare

	created, err := f.api.CreateRegisterEntry(ctx, req)
	if err != nil {
		t.Fatalf("CreateRegisterEntry: %v", err)
	}
	signed := created.GetEntry().GetAttachmentUrl()
	if !strings.HasPrefix(signed, bare+"?") || !strings.Contains(signed, "sig=") || !strings.Contains(signed, "expires=") {
		t.Fatalf("CreateRegisterEntry attachment_url = %q, want signed URL", signed)
	}

	listed, err := f.api.ListCashMovements(ctx, &poscashv1.ListCashMovementsRequest{SessionId: &f.tenant.sessionID})
	if err != nil {
		t.Fatalf("ListCashMovements: %v", err)
	}
	found := false
	for _, m := range listed.GetMovements() {
		if m.GetId() == created.GetEntry().GetId() {
			found = true
			if m.GetAttachmentUrl() != signed {
				t.Fatalf("ListCashMovements attachment_url = %q, want %q", m.GetAttachmentUrl(), signed)
			}
		}
	}
	if !found {
		t.Fatalf("entry %d not found in ListCashMovements", created.GetEntry().GetId())
	}

	mux := http.NewServeMux()
	cdn.New(db, nil, cdnBase, 0, "", secret).RegisterRoutes(mux)
	rec := httptest.NewRecorder()
	mux.ServeHTTP(rec, httptest.NewRequest(http.MethodHead, signed, nil))
	if rec.Code != http.StatusOK {
		t.Fatalf("HEAD %s = %d %q, want 200", signed, rec.Code, rec.Body.String())
	}
}
