package api

import (
	"context"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"

	"github.com/google/uuid"

	"github.com/voxire/onion/internal/modules/recruit/careers/internal/domain"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/platform/cdn"
	"github.com/voxire/onion/internal/testutil"
)

func TestResumeDownloadURL_SignsOwnedCDNLinkAndRefusesForeignCDNLink(t *testing.T) {
	db := testutil.OpenDB(t)
	svc := newCareersTestService(db)
	const (
		bizA          int64 = 993851
		bizB          int64 = 993852
		userA         int64 = 993853
		cdnBase             = "https://api.voxire.com"
		signingSecret       = "recruit-resume-signing-secret"
	)
	testutil.GrantBusinessAccess(t, db, bizA, userA)

	mineUUID := uuid.NewString()
	theirsUUID := uuid.NewString()
	for _, row := range []struct {
		id  string
		biz int64
	}{{mineUUID, bizA}, {theirsUUID, bizB}} {
		if _, err := db.ExecContext(context.Background(),
			`INSERT INTO cdn_files (file_uuid, business_id, is_public, storage_key, mime_type, size, original_filename)
			 VALUES (?, ?, FALSE, ?, 'application/pdf', 200, 'cv.pdf')`,
			row.id, row.biz, "originals/"+row.id+".pdf",
		); err != nil {
			t.Fatalf("seed cdn_files: %v", err)
		}
		id := row.id
		t.Cleanup(func() {
			_, _ = db.ExecContext(context.Background(), `DELETE FROM cdn_files WHERE file_uuid = ?`, id)
		})
	}

	career, err := svc.CreateCareer(context.Background(), domain.RecruitCareerInput{
		OwnerID:     userA,
		BusinessID:  bizA,
		Title:       "Barista",
		Slug:        "barista-" + uuid.NewString()[:8],
		Department:  "Cafe",
		Location:    "Beirut",
		Details:     "Make great coffee.",
		IsPublished: true,
	})
	if err != nil {
		t.Fatalf("CreateCareer: %v", err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(context.Background(), `DELETE FROM recruit_submissions WHERE business_id = ?`, bizA)
		_, _ = db.ExecContext(context.Background(), `DELETE FROM careers WHERE id = ?`, career.ID)
	})

	mineSubID, err := svc.CreateSubmission(context.Background(), domain.SubmissionInput{
		CareerID:      career.ID,
		OwnerID:       userA,
		BusinessID:    bizA,
		CandidateName: "Own CV",
		Email:         "own@example.test",
		ResumeURL:     cdnBase + "/files/" + mineUUID,
	})
	if err != nil {
		t.Fatalf("CreateSubmission own: %v", err)
	}
	foreignSubID, err := svc.CreateSubmission(context.Background(), domain.SubmissionInput{
		CareerID:      career.ID,
		OwnerID:       userA,
		BusinessID:    bizA,
		CandidateName: "Foreign CV",
		Email:         "foreign@example.test",
		ResumeURL:     cdnBase + "/files/" + theirsUUID,
	})
	if err != nil {
		t.Fatalf("CreateSubmission foreign: %v", err)
	}

	handler := &ResumeDownloadURLHandler{
		CareersService: svc,
		FileLinks:      cdn.NewFileURLs(db, cdnBase).WithSigningSecret(signingSecret),
	}
	ctx := authPkg.WithAuthUser(context.Background(), &authPkg.AuthUser{
		UserID:     userA,
		BusinessID: bizA,
		EffectiveAccess: &authorization.EffectiveAccess{
			BusinessID: bizA,
			Apps: []authorization.EffectiveAppAccess{{
				AppID:       authorization.AppRecruit,
				Licensed:    true,
				HasAccess:   true,
				Permissions: []string{"recruit:candidates:sensitive_view"},
			}},
		},
	})

	got, err := handler.Serve(ctx, &ResumeDownloadURLRequest{SubmissionID: mineSubID})
	if err != nil {
		t.Fatalf("Serve own CDN resume: %v", err)
	}
	if !strings.HasPrefix(got.URL, cdnBase+"/files/"+mineUUID+"?") || !strings.Contains(got.URL, "sig=") {
		t.Fatalf("URL = %q, want signed CDN URL", got.URL)
	}

	mux := http.NewServeMux()
	cdn.New(db, nil, cdnBase, 0, "", signingSecret).RegisterRoutes(mux)
	rec := httptest.NewRecorder()
	mux.ServeHTTP(rec, httptest.NewRequest(http.MethodHead, got.URL, nil))
	if rec.Code != http.StatusOK {
		t.Fatalf("HEAD %s = %d %q, want 200", got.URL, rec.Code, rec.Body.String())
	}

	if _, err := handler.Serve(ctx, &ResumeDownloadURLRequest{SubmissionID: foreignSubID}); err == nil {
		t.Fatal("Serve signed another business's CDN resume URL")
	}
}
