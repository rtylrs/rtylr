package api_test

import (
	"context"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"

	"github.com/google/uuid"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/api"
	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/platform/cdn"
	"github.com/voxire/onion/internal/testutil"
	taskv2 "github.com/voxire/voxie/gen/go/flow/task/v2"
)

func TestFlowAttachments_SignedDeliveryAndTenantIsolation(t *testing.T) {
	f := newRoleFixture(t)
	db := testutil.OpenDB(t)
	const cdnBase = "https://api.voxire.com"
	const signingSecret = "flow-attachment-signing-secret"
	const otherBusinessID int64 = 907399

	taskID := f.newPopulatedTask(t)
	ctx := ctxAs(roleOwnerID)
	handler := api.NewTaskAPIV2(f.service)
	handler.FileLinks = cdn.NewFileURLs(db, cdnBase).WithSigningSecret(signingSecret)

	mineUUID := uuid.NewString()
	preExistingUUID := uuid.NewString()
	theirsUUID := uuid.NewString()
	for _, row := range []struct {
		id  string
		biz int64
	}{
		{mineUUID, testutil.BusinessID},
		{preExistingUUID, testutil.BusinessID},
		{theirsUUID, otherBusinessID},
	} {
		if _, err := db.ExecContext(context.Background(),
			`INSERT INTO cdn_files (file_uuid, business_id, is_public, storage_key, mime_type, size, original_filename)
			 VALUES (?, ?, FALSE, ?, 'image/png', 100, 'shot.png')`,
			row.id, row.biz, "originals/"+row.id+".png",
		); err != nil {
			t.Fatalf("seed cdn_files: %v", err)
		}
		id := row.id
		t.Cleanup(func() {
			_, _ = db.ExecContext(context.Background(), `DELETE FROM cdn_files WHERE file_uuid = ?`, id)
		})
	}

	bareMine := cdnBase + "/files/" + mineUUID
	barePreExisting := cdnBase + "/files/" + preExistingUUID
	bareTheirs := cdnBase + "/files/" + theirsUUID

	// Already-stored attachment (bare URL saved before the fix) opens via GetAttachments.
	if _, err := f.repo.CreateAttachment(ctx, domain.TaskAttachmentInput{
		TaskID: taskID, OwnerID: roleOwnerID, BusinessID: testutil.BusinessID,
		Name: "legacy.png", URL: barePreExisting, Size: 100, UploadedBy: roleOwnerID,
	}); err != nil {
		t.Fatalf("seed pre-existing attachment: %v", err)
	}

	// Refuses attaching another business's CDN file.
	size := int64(100)
	if _, err := handler.CreateAttachment(ctx, &taskv2.CreateAttachmentRequest{
		TaskId: taskID, Name: "stolen.png", Url: bareTheirs, Size: &size,
	}); err == nil {
		t.Fatal("CreateAttachment accepted another business's CDN file")
	}

	// Creating a new attachment stores canonical bare URL and reads back signed.
	if _, err := handler.CreateAttachment(ctx, &taskv2.CreateAttachmentRequest{
		TaskId: taskID, Name: "evidence.png", Url: bareMine, Size: &size,
	}); err != nil {
		t.Fatalf("CreateAttachment: %v", err)
	}

	res, err := handler.GetAttachments(ctx, &taskv2.GetAttachmentsRequest{TaskId: taskID})
	if err != nil {
		t.Fatalf("GetAttachments: %v", err)
	}
	if len(res.GetAttachments()) != 2 {
		t.Fatalf("len(attachments) = %d, want 2", len(res.GetAttachments()))
	}

	mux := http.NewServeMux()
	cdn.New(db, nil, cdnBase, 0, "", signingSecret).RegisterRoutes(mux)

	for _, att := range res.GetAttachments() {
		if !strings.Contains(att.GetUrl(), "sig=") || !strings.Contains(att.GetUrl(), "expires=") {
			t.Fatalf("attachment %q url = %q, want signed delivery URL", att.GetName(), att.GetUrl())
		}
		rec := httptest.NewRecorder()
		mux.ServeHTTP(rec, httptest.NewRequest(http.MethodHead, att.GetUrl(), nil))
		if rec.Code != http.StatusOK {
			t.Fatalf("HEAD %s = %d %q, want 200", att.GetUrl(), rec.Code, rec.Body.String())
		}
	}
}
