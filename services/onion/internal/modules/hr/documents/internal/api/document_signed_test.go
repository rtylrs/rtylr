package api

import (
	"context"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"

	"github.com/google/uuid"

	"github.com/voxire/onion/internal/modules/hr/documents/internal/application"
	moduleinfra "github.com/voxire/onion/internal/modules/hr/documents/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/cdn"
	"github.com/voxire/onion/internal/testutil"
	hrdocumentv1 "github.com/voxire/voxie/gen/go/hr/document/v1"
)

func TestDocuments_SignedDeliveryAndTenantIsolation(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	const (
		bizA          int64 = 993055
		bizB          int64 = 993056
		userA         int64 = 994055
		cdnBase             = "https://api.voxire.com"
		signingSecret       = "hr-doc-signing-secret"
	)
	testutil.GrantBusinessAccess(t, db, bizA, userA)
	t.Cleanup(func() {
		_, _ = db.ExecContext(context.Background(), `DELETE FROM hr_documents WHERE business_id = ?`, bizA)
	})

	mineUUID := uuid.NewString()
	theirsUUID := uuid.NewString()
	for _, row := range []struct {
		id  string
		biz int64
	}{{mineUUID, bizA}, {theirsUUID, bizB}} {
		if _, err := db.ExecContext(ctx,
			`INSERT INTO cdn_files (file_uuid, business_id, is_public, storage_key, mime_type, size, original_filename)
			 VALUES (?, ?, FALSE, ?, 'application/pdf', 150, 'contract.pdf')`,
			row.id, row.biz, "originals/"+row.id+".pdf",
		); err != nil {
			t.Fatalf("seed cdn_files: %v", err)
		}
		id := row.id
		t.Cleanup(func() {
			_, _ = db.ExecContext(context.Background(), `DELETE FROM cdn_files WHERE file_uuid = ?`, id)
		})
	}

	api := NewDocumentAPI(application.NewService(ctx, moduleinfra.NewRepository(db)))
	api.FileLinks = cdn.NewFileURLs(db, cdnBase).WithSigningSecret(signingSecret)
	authCtx := documentAPIAuthContext(bizA, userA, "hr:employees:view", "hr:employees:manage")

	if _, err := api.CreateDocument(authCtx, &hrdocumentv1.CreateDocumentRequest{
		Name:    "Foreign doc",
		Type:    "contract",
		FileUrl: cdnBase + "/files/" + theirsUUID,
	}); err == nil {
		t.Fatal("CreateDocument accepted another business's CDN file")
	}

	created, err := api.CreateDocument(authCtx, &hrdocumentv1.CreateDocumentRequest{
		Name:    "Contract",
		Type:    "contract",
		FileUrl: cdnBase + "/files/" + mineUUID,
	})
	if err != nil {
		t.Fatalf("CreateDocument: %v", err)
	}

	listed, err := api.ListDocuments(authCtx, &hrdocumentv1.ListDocumentsRequest{})
	if err != nil {
		t.Fatalf("ListDocuments: %v", err)
	}
	var gotURL string
	for _, d := range listed.GetDocuments() {
		if d.GetId() == created.GetId() {
			gotURL = d.GetFileUrl()
		}
	}
	if !strings.HasPrefix(gotURL, cdnBase+"/files/"+mineUUID+"?") || !strings.Contains(gotURL, "sig=") {
		t.Fatalf("ListDocuments file_url = %q, want signed CDN URL", gotURL)
	}

	mux := http.NewServeMux()
	cdn.New(db, nil, cdnBase, 0, "", signingSecret).RegisterRoutes(mux)
	rec := httptest.NewRecorder()
	mux.ServeHTTP(rec, httptest.NewRequest(http.MethodHead, gotURL, nil))
	if rec.Code != http.StatusOK {
		t.Fatalf("HEAD %s = %d %q, want 200", gotURL, rec.Code, rec.Body.String())
	}
}
