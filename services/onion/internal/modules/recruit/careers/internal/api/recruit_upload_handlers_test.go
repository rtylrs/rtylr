package api

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"mime/multipart"
	"net/http"
	"net/http/httptest"
	"net/textproto"
	"strings"
	"testing"

	"github.com/voxire/onion/internal/modules/recruit/careers/internal/domain"
	"github.com/voxire/onion/internal/platform/storage"
	"github.com/voxire/onion/internal/testutil"
)

const (
	resumeUploadTestBusinessID int64 = 993801
	resumeUploadTestOwnerID    int64 = 993802
)

type fakeResumeUploader struct {
	key         string
	contentType string
	body        []byte
	err         error
	calls       int
}

func (f *fakeResumeUploader) Upload(_ context.Context, key, contentType string, body io.Reader) error {
	f.calls++
	if f.err != nil {
		return f.err
	}
	data, err := io.ReadAll(body)
	if err != nil {
		return err
	}
	f.key = key
	f.contentType = contentType
	f.body = data
	return nil
}

func buildResumeUploadRequest(t *testing.T, slug, careerSlug, fileName, contentType string, content []byte) *http.Request {
	t.Helper()
	var buf bytes.Buffer
	writer := multipart.NewWriter(&buf)
	if slug != "" {
		if err := writer.WriteField("slug", slug); err != nil {
			t.Fatalf("WriteField(slug): %v", err)
		}
	}
	if careerSlug != "" {
		if err := writer.WriteField("career_slug", careerSlug); err != nil {
			t.Fatalf("WriteField(career_slug): %v", err)
		}
	}
	if fileName != "" {
		header := make(textproto.MIMEHeader)
		header.Set("Content-Disposition", fmt.Sprintf(`form-data; name="file"; filename=%q`, fileName))
		if contentType != "" {
			header.Set("Content-Type", contentType)
		}
		part, err := writer.CreatePart(header)
		if err != nil {
			t.Fatalf("CreatePart: %v", err)
		}
		if _, err := part.Write(content); err != nil {
			t.Fatalf("part.Write: %v", err)
		}
	}
	if err := writer.Close(); err != nil {
		t.Fatalf("writer.Close: %v", err)
	}
	req := httptest.NewRequest(http.MethodPost, "/recruit/public/resume-upload", &buf)
	req.Header.Set("Content-Type", writer.FormDataContentType())
	return req
}

func TestResumeUploadHandler(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	service := newCareersTestService(db)

	const (
		brandSlug   = "upload-test-coffee"
		openSlug    = "head-barista"
		draftSlug   = "secret-role"
	)

	t.Cleanup(func() {
		_, _ = db.ExecContext(ctx, `DELETE FROM careers WHERE business_id = ?`, resumeUploadTestBusinessID)
		_, _ = db.ExecContext(ctx, `DELETE FROM careers_customizations WHERE owner_id = ?`, resumeUploadTestOwnerID)
	})

	if err := service.UpsertCustomization(ctx, domain.CustomizationInput{
		OwnerID:    resumeUploadTestOwnerID,
		BusinessID: resumeUploadTestBusinessID,
		Slug:       brandSlug,
		BrandName:  "Upload Test Coffee",
	}); err != nil {
		t.Fatalf("UpsertCustomization: %v", err)
	}

	openCareer, err := service.CreateCareer(ctx, domain.RecruitCareerInput{
		OwnerID:     resumeUploadTestOwnerID,
		BusinessID:  resumeUploadTestBusinessID,
		Slug:        openSlug,
		Title:       "Head Barista",
		Details:     "Dial in espresso.",
		IsPublished: true,
	})
	if err != nil {
		t.Fatalf("CreateCareer(open): %v", err)
	}

	if _, err := service.CreateCareer(ctx, domain.RecruitCareerInput{
		OwnerID:     resumeUploadTestOwnerID,
		BusinessID:  resumeUploadTestBusinessID,
		Slug:        draftSlug,
		Title:       "Secret Role",
		Details:     "Not published.",
		IsPublished: false,
	}); err != nil {
		t.Fatalf("CreateCareer(draft): %v", err)
	}

	origUploader := defaultResumeUploader
	t.Cleanup(func() { defaultResumeUploader = origUploader })

	handler := ResumeUploadHandler(service)

	t.Run("uploads a valid PDF and returns a tenant-scoped key", func(t *testing.T) {
		fake := &fakeResumeUploader{}
		defaultResumeUploader = func() (resumeObjectUploader, error) { return fake, nil }

		pdfBytes := append([]byte("%PDF-1.7\n"), bytes.Repeat([]byte("A"), 1024)...)
		req := buildResumeUploadRequest(t, brandSlug, openSlug, "Jane Doe CV.pdf", "application/pdf", pdfBytes)
		rec := httptest.NewRecorder()
		handler.ServeHTTP(rec, req)

		if rec.Code != http.StatusOK {
			t.Fatalf("status = %d, want 200; body=%s", rec.Code, rec.Body.String())
		}
		var resp ResumeUploadResponse
		if err := json.Unmarshal(rec.Body.Bytes(), &resp); err != nil {
			t.Fatalf("unmarshal response: %v", err)
		}
		wantPrefix := fmt.Sprintf("resumes/%d/%d/", resumeUploadTestOwnerID, openCareer.ID)
		if !strings.HasPrefix(resp.Key, wantPrefix) || !strings.HasSuffix(resp.Key, "-jane-doe-cv.pdf") {
			t.Fatalf("key = %q, want prefix %q and suffix -jane-doe-cv.pdf", resp.Key, wantPrefix)
		}
		if resp.MaxBytes != storage.MaxResumeBytes {
			t.Fatalf("max_bytes = %d, want %d", resp.MaxBytes, storage.MaxResumeBytes)
		}
		if fake.calls != 1 || fake.contentType != "application/pdf" || !bytes.Equal(fake.body, pdfBytes) {
			t.Fatalf("uploader got calls=%d contentType=%q bodyLen=%d, want 1 application/pdf %d", fake.calls, fake.contentType, len(fake.body), len(pdfBytes))
		}
		if !isOwnedResumeURL(resp.Key, resumeUploadTestOwnerID, openCareer.ID) {
			t.Fatalf("uploaded key %q is not accepted by isOwnedResumeURL", resp.Key)
		}
	})

	t.Run("infers DOCX MIME type when browser sends application/octet-stream", func(t *testing.T) {
		fake := &fakeResumeUploader{}
		defaultResumeUploader = func() (resumeObjectUploader, error) { return fake, nil }

		docxBytes := append([]byte("PK\x03\x04"), []byte("word/document.xml")...)
		req := buildResumeUploadRequest(t, brandSlug, openSlug, "resume.docx", "application/octet-stream", docxBytes)
		rec := httptest.NewRecorder()
		handler.ServeHTTP(rec, req)

		if rec.Code != http.StatusOK {
			t.Fatalf("status = %d, want 200; body=%s", rec.Code, rec.Body.String())
		}
		wantCT := "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
		if fake.contentType != wantCT {
			t.Fatalf("contentType = %q, want %q", fake.contentType, wantCT)
		}
	})

	t.Run("rejects disguised non-PDF file without touching storage", func(t *testing.T) {
		fake := &fakeResumeUploader{}
		defaultResumeUploader = func() (resumeObjectUploader, error) { return fake, nil }

		req := buildResumeUploadRequest(t, brandSlug, openSlug, "fake.pdf", "application/pdf", []byte("<html><script>alert(1)</script></html>"))
		rec := httptest.NewRecorder()
		handler.ServeHTTP(rec, req)

		if rec.Code != http.StatusBadRequest {
			t.Fatalf("status = %d, want 400; body=%s", rec.Code, rec.Body.String())
		}
		if fake.calls != 0 {
			t.Fatalf("uploader calls = %d, want 0", fake.calls)
		}
	})

	t.Run("rejects unpublished career with 404 without touching storage", func(t *testing.T) {
		fake := &fakeResumeUploader{}
		defaultResumeUploader = func() (resumeObjectUploader, error) { return fake, nil }

		req := buildResumeUploadRequest(t, brandSlug, draftSlug, "cv.pdf", "application/pdf", []byte("%PDF-1.4\nhello"))
		rec := httptest.NewRecorder()
		handler.ServeHTTP(rec, req)

		if rec.Code != http.StatusNotFound {
			t.Fatalf("status = %d, want 404; body=%s", rec.Code, rec.Body.String())
		}
		if fake.calls != 0 {
			t.Fatalf("uploader calls = %d, want 0", fake.calls)
		}
	})

	t.Run("surfaces storage failure as 500", func(t *testing.T) {
		fake := &fakeResumeUploader{err: errors.New("s3 unavailable")}
		defaultResumeUploader = func() (resumeObjectUploader, error) { return fake, nil }

		req := buildResumeUploadRequest(t, brandSlug, openSlug, "cv.pdf", "application/pdf", []byte("%PDF-1.4\nhello"))
		rec := httptest.NewRecorder()
		handler.ServeHTTP(rec, req)

		if rec.Code != http.StatusInternalServerError {
			t.Fatalf("status = %d, want 500; body=%s", rec.Code, rec.Body.String())
		}
	})
}
