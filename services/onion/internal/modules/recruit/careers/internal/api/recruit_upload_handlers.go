package api

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"strings"
	"time"

	"github.com/google/uuid"

	"github.com/voxire/onion/internal/modules/recruit/careers/internal/application"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/platform/storage"
	"github.com/voxire/onion/internal/platform/tenant"
)

// ─────────────────────────────────────────────
// Route declarations
// ─────────────────────────────────────────────

func ResumeUploadURLRoutes() []string   { return []string{"/recruit/public/resume-upload-url"} }
func ResumeUploadRoutes() []string      { return []string{"/recruit/public/resume-upload"} }
func ResumeDownloadURLRoutes() []string { return []string{"/recruit/submissions/resume-url"} }

const maxResumeUploadMultipartBytes = storage.MaxResumeBytes + (512 << 10)

type resumeObjectUploader interface {
	Upload(ctx context.Context, key, contentType string, body io.Reader) error
}

// defaultResumeUploader resolves the default object storage client; tests swap
// it to verify multipart upload behavior without requiring live S3/Floci.
var defaultResumeUploader = func() (resumeObjectUploader, error) {
	return storage.Default()
}

// ─────────────────────────────────────────────
// POST /recruit/public/resume-upload-url  (anonymous)
//
// Returns a short-lived presigned PUT URL the candidate's browser
// uploads to directly. We keep the backend out of the file-bytes path
// so a 5 MB PDF doesn't occupy an API worker for the duration of the
// upload.
// ─────────────────────────────────────────────

type ResumeUploadURLHandler struct {
	CareersService *application.Service
}

type ResumeUploadURLRequest struct {
	Slug        string `json:"slug"`
	CareerSlug  string `json:"career_slug"`
	FileName    string `json:"file_name"`
	ContentType string `json:"content_type"`
}

type ResumeUploadURLResponse struct {
	// UploadURL is the short-lived presigned PUT URL.
	UploadURL string `json:"upload_url"`
	// Key is the R2 object key. The client should send it back on the
	// apply call as the resume_url so we can build a signed read URL
	// later without the client needing to keep the full URL around.
	Key string `json:"key"`
	// ExpiresAt is when the presigned URL stops working. The frontend
	// uses this to decide if it needs to re-request before retrying.
	ExpiresAt string `json:"expires_at"`
	// MaxBytes mirrors the server-side ceiling so the client can fail
	// fast before even starting the upload.
	MaxBytes int64 `json:"max_bytes"`
}

func (h *ResumeUploadURLHandler) Validate(_ context.Context, req *ResumeUploadURLRequest) error {
	if req.Slug == "" || req.CareerSlug == "" {
		return onekiterrors.New(http.StatusBadRequest, "slug and career_slug are required")
	}
	if req.FileName == "" {
		return onekiterrors.New(http.StatusBadRequest, "file_name is required")
	}
	if req.ContentType == "" {
		return onekiterrors.New(http.StatusBadRequest, "content_type is required")
	}
	if !storage.AllowedResumeContentTypes[req.ContentType] {
		return onekiterrors.New(http.StatusBadRequest, "Only PDF or Word resumes are accepted")
	}
	return nil
}

func (h *ResumeUploadURLHandler) Serve(ctx context.Context, req *ResumeUploadURLRequest) (ResumeUploadURLResponse, error) {
	// Resolve the career before handing out an upload URL — stops
	// anyone from using the presigner as free S3 for unrelated files.
	custom, err := h.CareersService.GetCustomizationBySlug(ctx, req.Slug)
	if err != nil {
		return ResumeUploadURLResponse{}, onekiterrors.New(http.StatusNotFound, "Careers page not found")
	}
	career, err := h.CareersService.GetCareerBySlug(ctx, custom.BusinessID, req.CareerSlug)
	if err != nil || !career.IsPublished {
		return ResumeUploadURLResponse{}, onekiterrors.New(http.StatusNotFound, "Role not found or no longer open")
	}

	client, err := storage.Default()
	if err != nil {
		code, msg := storage.BuildHTTPError(err)
		return ResumeUploadURLResponse{}, onekiterrors.New(code, msg)
	}

	// Object layout: resumes/<owner>/<career>/<uuid>-<sanitized-name>
	// — tenant-scoped so listing a bucket prefix can quickly pull
	// every submission for one business without a join through the DB.
	safeName := storage.SanitizeObjectKey(req.FileName)
	key := fmt.Sprintf("resumes/%d/%d/%s-%s", custom.OwnerID, career.ID, uuid.NewString(), safeName)

	const expiresIn = 15 * time.Minute
	uploadURL, err := client.PresignUpload(ctx, key, req.ContentType, 0, expiresIn)
	if err != nil {
		return ResumeUploadURLResponse{}, onekiterrors.New(http.StatusInternalServerError, "Failed to generate upload URL")
	}

	return ResumeUploadURLResponse{
		UploadURL: uploadURL,
		Key:       key,
		ExpiresAt: time.Now().Add(expiresIn).UTC().Format(time.RFC3339),
		MaxBytes:  storage.MaxResumeBytes,
	}, nil
}

// ─────────────────────────────────────────────
// POST /recruit/public/resume-upload  (anonymous, multipart/form-data)
//
// Receives the candidate's CV through the API so public careers pages
// do not depend on cross-origin browser PUTs to S3.
// ─────────────────────────────────────────────

type ResumeUploadResponse struct {
	Key      string `json:"key"`
	MaxBytes int64  `json:"max_bytes"`
}

func ResumeUploadHandler(careersService *application.Service) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		r.Body = http.MaxBytesReader(w, r.Body, maxResumeUploadMultipartBytes)
		// #nosec G120 -- MaxBytesReader caps the complete request before parsing.
		if err := r.ParseMultipartForm(storage.MaxResumeBytes); err != nil {
			var maxErr *http.MaxBytesError
			if errors.As(err, &maxErr) {
				writeApplyError(w, http.StatusRequestEntityTooLarge, "Resume must be 10 MB or smaller")
				return
			}
			writeApplyError(w, http.StatusBadRequest, "Invalid multipart form")
			return
		}

		slug := strings.TrimSpace(r.FormValue("slug"))
		careerSlug := strings.TrimSpace(r.FormValue("career_slug"))
		if slug == "" || careerSlug == "" {
			writeApplyError(w, http.StatusBadRequest, "slug and career_slug are required")
			return
		}

		file, header, err := r.FormFile("file")
		if err != nil {
			writeApplyError(w, http.StatusBadRequest, "file is required")
			return
		}
		defer file.Close()

		if header.Size <= 0 {
			writeApplyError(w, http.StatusBadRequest, "Resume file is empty")
			return
		}
		if header.Size > storage.MaxResumeBytes {
			writeApplyError(w, http.StatusRequestEntityTooLarge, "Resume must be 10 MB or smaller")
			return
		}

		contentType := resolveResumeContentType(header.Header.Get("Content-Type"), header.Filename)
		if !storage.AllowedResumeContentTypes[contentType] {
			writeApplyError(w, http.StatusBadRequest, "Only PDF or Word resumes are accepted")
			return
		}

		sniff := make([]byte, 512)
		n, readErr := io.ReadFull(file, sniff)
		if readErr != nil && !errors.Is(readErr, io.EOF) && !errors.Is(readErr, io.ErrUnexpectedEOF) {
			writeApplyError(w, http.StatusBadRequest, "Could not read resume file")
			return
		}
		sniff = sniff[:n]
		if !matchesResumeSignature(contentType, sniff) {
			writeApplyError(w, http.StatusBadRequest, "Only PDF or Word resumes are accepted")
			return
		}

		ctx := r.Context()
		custom, err := careersService.GetCustomizationBySlug(ctx, slug)
		if err != nil {
			writeApplyError(w, http.StatusNotFound, "Careers page not found")
			return
		}
		career, err := careersService.GetCareerBySlug(ctx, custom.BusinessID, careerSlug)
		if err != nil || !career.IsPublished {
			writeApplyError(w, http.StatusNotFound, "Role not found or no longer open")
			return
		}

		uploader, err := defaultResumeUploader()
		if err != nil {
			code, msg := storage.BuildHTTPError(err)
			writeApplyError(w, code, msg)
			return
		}

		safeName := storage.SanitizeObjectKey(header.Filename)
		key := fmt.Sprintf("resumes/%d/%d/%s-%s", custom.OwnerID, career.ID, uuid.NewString(), safeName)
		body := io.MultiReader(bytes.NewReader(sniff), file)
		if uploadErr := uploader.Upload(ctx, key, contentType, body); uploadErr != nil {
			logger.Ctx(ctx).Error("Failed to upload recruit resume",
				logger.Error(uploadErr),
				logger.String("key", key),
			)
			writeApplyError(w, http.StatusInternalServerError, "Failed to upload resume")
			return
		}

		w.Header().Set("Content-Type", "application/json")
		w.WriteHeader(http.StatusOK)
		_ = json.NewEncoder(w).Encode(ResumeUploadResponse{
			Key:      key,
			MaxBytes: storage.MaxResumeBytes,
		})
	}
}

func resolveResumeContentType(headerContentType, filename string) string {
	ct := strings.TrimSpace(strings.Split(headerContentType, ";")[0])
	if ct == "" || ct == "application/octet-stream" {
		lower := strings.ToLower(filename)
		switch {
		case strings.HasSuffix(lower, ".pdf"):
			return "application/pdf"
		case strings.HasSuffix(lower, ".docx"):
			return "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
		case strings.HasSuffix(lower, ".doc"):
			return "application/msword"
		}
	}
	return ct
}

func matchesResumeSignature(contentType string, head []byte) bool {
	switch contentType {
	case "application/pdf":
		return bytes.HasPrefix(head, []byte("%PDF-"))
	case "application/vnd.openxmlformats-officedocument.wordprocessingml.document":
		return bytes.HasPrefix(head, []byte("PK\x03\x04")) || bytes.HasPrefix(head, []byte("PK\x05\x06"))
	case "application/msword":
		return bytes.HasPrefix(head, []byte{0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1})
	default:
		return false
	}
}

// ─────────────────────────────────────────────
// GET /recruit/submissions/resume-url?submission_id=<id>  (authenticated)
//
// Returns a 1-hour signed read URL for HR to open a candidate's
// resume. We don't return the R2 URL in ListSubmissions because those
// URLs would otherwise live forever in browser history; signing on
// demand keeps each view time-boxed.
// ─────────────────────────────────────────────

// FileLinks signs legacy CDN resume links scoped to the owning business.
type FileLinks interface {
	IsCDNFileURL(rawURL string) bool
	SignForBusiness(ctx context.Context, businessID int64, rawURL string) (string, error)
}

type ResumeDownloadURLHandler struct {
	CareersService *application.Service
	FileLinks      FileLinks
}

type ResumeDownloadURLRequest struct {
	SubmissionID int64 `json:"submission_id"`
}

type ResumeDownloadURLResponse struct {
	URL       string `json:"url"`
	ExpiresAt string `json:"expires_at"`
}

func (h *ResumeDownloadURLHandler) Validate(_ context.Context, req *ResumeDownloadURLRequest) error {
	if req.SubmissionID == 0 {
		return onekiterrors.New(http.StatusBadRequest, "submission_id is required")
	}
	return nil
}

func (h *ResumeDownloadURLHandler) Serve(ctx context.Context, req *ResumeDownloadURLRequest) (ResumeDownloadURLResponse, error) {
	authUser, err := requireRecruitPermission(ctx, "recruit:candidates:sensitive_view")
	if err != nil {
		return ResumeDownloadURLResponse{}, err
	}
	businessID, bizErr := tenant.ResolveBusinessID(ctx, authUser.BusinessID, authUser.UserID)
	if bizErr != nil {
		return ResumeDownloadURLResponse{}, onekiterrors.PermissionDenied()
	}

	// Query the requested submission directly, with tenant scoping in SQL.
	// Loading the full submission list here used memory and DB time in
	// proportion to every applicant for a single resume download.
	resumeKey, err := h.CareersService.GetSubmissionResumeURL(ctx, businessID, req.SubmissionID)
	if err != nil {
		if errors.Is(err, application.ErrNotFound) {
			return ResumeDownloadURLResponse{}, onekiterrors.New(http.StatusNotFound, "Submission not found or has no resume")
		}
		return ResumeDownloadURLResponse{}, onekiterrors.New(http.StatusInternalServerError, "Failed to locate submission")
	}
	if resumeKey == "" {
		return ResumeDownloadURLResponse{}, onekiterrors.New(http.StatusNotFound, "Submission not found or has no resume")
	}

	// Legacy rows may still carry a full URL rather than an R2 key.
	// If it points to our CDN, sign it scoped to this business so private
	// files open cleanly and another business's file is refused; external
	// URLs pass through as-is.
	if strings.HasPrefix(resumeKey, "http://") || strings.HasPrefix(resumeKey, "https://") {
		if h.FileLinks != nil && h.FileLinks.IsCDNFileURL(resumeKey) {
			signed, signErr := h.FileLinks.SignForBusiness(ctx, businessID, resumeKey)
			if signErr != nil {
				return ResumeDownloadURLResponse{}, onekiterrors.New(http.StatusInternalServerError, "Failed to generate resume URL")
			}
			if signed == "" {
				return ResumeDownloadURLResponse{}, onekiterrors.New(http.StatusNotFound, "Submission not found or has no resume")
			}
			return ResumeDownloadURLResponse{
				URL:       signed,
				ExpiresAt: time.Now().Add(time.Hour).UTC().Format(time.RFC3339),
			}, nil
		}
		return ResumeDownloadURLResponse{
			URL:       resumeKey,
			ExpiresAt: time.Now().Add(24 * time.Hour).UTC().Format(time.RFC3339),
		}, nil
	}

	client, err := storage.Default()
	if err != nil {
		code, msg := storage.BuildHTTPError(err)
		return ResumeDownloadURLResponse{}, onekiterrors.New(code, msg)
	}

	const expiresIn = time.Hour
	downloadURL, err := client.PresignDownload(ctx, resumeKey, expiresIn)
	if err != nil {
		return ResumeDownloadURLResponse{}, onekiterrors.New(http.StatusInternalServerError, "Failed to generate resume URL")
	}
	return ResumeDownloadURLResponse{
		URL:       downloadURL,
		ExpiresAt: time.Now().Add(expiresIn).UTC().Format(time.RFC3339),
	}, nil
}
