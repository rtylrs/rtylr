package cdn

import (
	"context"
	"net/http"
	"net/http/httptest"
	"net/url"
	"strings"
	"testing"
	"time"

	"github.com/google/uuid"

	"github.com/voxire/onion/internal/testutil"
)

// TestFileURLsBelongTo checks the link another module stores for an upload:
// only {base}/files/{uuid} of a file this business uploaded is accepted.
func TestFileURLsBelongTo(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	const businessA = testutil.BusinessID
	const businessB int64 = 9200301
	mine, theirs := uuid.NewString(), uuid.NewString()
	for _, f := range []struct {
		id       string
		business int64
	}{{mine, businessA}, {theirs, businessB}} {
		if _, err := db.ExecContext(ctx, `INSERT INTO cdn_files (file_uuid, business_id, is_public, storage_key, mime_type, size, original_filename) VALUES (?, ?, FALSE, ?, 'image/jpeg', 10, 'receipt.jpg')`,
			f.id, f.business, "originals/"+f.id+".jpg"); err != nil {
			t.Fatal(err)
		}
		id := f.id
		t.Cleanup(func() { _, _ = db.ExecContext(ctx, `DELETE FROM cdn_files WHERE file_uuid = ?`, id) })
	}
	urls := NewFileURLs(db, "https://cdn.example.test/")
	for _, tc := range []struct {
		name string
		url  string
		want bool
	}{
		{"this business's file", "https://cdn.example.test/files/" + mine, true},
		{"another business's file", "https://cdn.example.test/files/" + theirs, false},
		{"a file nobody uploaded", "https://cdn.example.test/files/" + uuid.NewString(), false},
		{"another host", "https://elsewhere.example.test/files/" + mine, false},
		{"an image transformation path", "https://cdn.example.test/images/" + mine, false},
		{"a query string", "https://cdn.example.test/files/" + mine + "?x=1", false},
		{"not a uuid", "https://cdn.example.test/files/receipt.jpg", false},
		{"empty", "", false},
	} {
		t.Run(tc.name, func(t *testing.T) {
			got, err := urls.BelongsTo(ctx, businessA, tc.url)
			if err != nil || got != tc.want {
				t.Fatalf("BelongsTo(%q) = %t, %v; want %t", tc.url, got, err, tc.want)
			}
		})
	}
	// A base configured with a trailing slash: the link an upload returns
	// and the one the check expects are the same.
	returned := New(db, nil, "https://cdn.example.test/", 0, "", "").fileURL(mine)
	if returned != "https://cdn.example.test/files/"+mine {
		t.Fatalf("upload link = %q, want a single slash before files", returned)
	}
	if got, err := urls.BelongsTo(ctx, businessA, returned); err != nil || !got {
		t.Fatalf("the returned link was refused: %t, %v", got, err)
	}
	if got, _ := NewFileURLs(db, "").BelongsTo(ctx, businessA, "/files/"+mine); got {
		t.Fatal("with no CDN base URL configured every link must be refused")
	}
}

func TestFileURLs_SignForBusinessAndCanonicalize(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	const businessA = testutil.BusinessID
	const businessB int64 = 9200302
	const cdnBase = "https://api.voxire.com"
	const secret = "file-urls-signing-secret"

	minePrivate := seedFile(t, db, businessA, false)
	minePublic := seedFile(t, db, businessA, true)
	theirsPrivate := seedFile(t, db, businessB, false)
	missing := uuid.NewString()

	urls := NewFileURLs(db, cdnBase).WithSigningSecret(secret)
	mux := http.NewServeMux()
	New(db, nil, cdnBase, 0, "", secret).RegisterRoutes(mux)

	t.Run("signs owned private file and signed URL serves 200 while bare URL returns 404", func(t *testing.T) {
		bare := cdnBase + "/files/" + minePrivate

		bareRec := httptest.NewRecorder()
		mux.ServeHTTP(bareRec, httptest.NewRequest(http.MethodGet, bare, nil))
		if bareRec.Code != http.StatusNotFound {
			t.Fatalf("unsigned GET = %d, want 404", bareRec.Code)
		}

		signed, err := urls.SignForBusiness(ctx, businessA, bare)
		if err != nil {
			t.Fatalf("SignForBusiness: %v", err)
		}
		if !strings.HasPrefix(signed, bare+"?") || !strings.Contains(signed, "expires=") || !strings.Contains(signed, "sig=") {
			t.Fatalf("signed = %q, want signed URL under %s", signed, bare)
		}

		headRec := httptest.NewRecorder()
		mux.ServeHTTP(headRec, httptest.NewRequest(http.MethodHead, signed, nil))
		if headRec.Code != http.StatusOK {
			t.Fatalf("signed HEAD = %d %q, want 200", headRec.Code, headRec.Body.String())
		}

		if got := urls.CanonicalURL(signed); got != bare {
			t.Fatalf("CanonicalURL(signed) = %q, want %q", got, bare)
		}
	})

	t.Run("signs legacy CDN host and relative file path", func(t *testing.T) {
		for _, stored := range []string{
			"https://cdn.voxire.com/files/" + minePrivate,
			"/files/" + minePrivate,
		} {
			signed, err := urls.SignForBusiness(ctx, businessA, stored)
			if err != nil {
				t.Fatalf("SignForBusiness(%q): %v", stored, err)
			}
			if !strings.HasPrefix(signed, cdnBase+"/files/"+minePrivate+"?") {
				t.Fatalf("SignForBusiness(%q) = %q, want rewritten signed URL", stored, signed)
			}
			headRec := httptest.NewRecorder()
			mux.ServeHTTP(headRec, httptest.NewRequest(http.MethodHead, signed, nil))
			if headRec.Code != http.StatusOK {
				t.Fatalf("signed HEAD for %q = %d, want 200", stored, headRec.Code)
			}
		}
	})

	t.Run("refuses another business private file", func(t *testing.T) {
		theirsURL := cdnBase + "/files/" + theirsPrivate
		signed, err := urls.SignForBusiness(ctx, businessA, theirsURL)
		if err != nil {
			t.Fatalf("SignForBusiness: %v", err)
		}
		if signed != "" {
			t.Fatalf("SignForBusiness for another business = %q, want empty", signed)
		}
	})

	t.Run("expired signed link is refused with 403", func(t *testing.T) {
		expired := urls.signFilePath(minePrivate, time.Now().Add(-time.Minute).Unix(), secret)
		parsed, err := url.Parse(expired)
		if err != nil {
			t.Fatal(err)
		}
		rec := httptest.NewRecorder()
		mux.ServeHTTP(rec, httptest.NewRequest(http.MethodHead, parsed.RequestURI(), nil))
		if rec.Code != http.StatusForbidden || !strings.Contains(rec.Body.String(), "signed url expired") {
			t.Fatalf("expired HEAD = %d %q, want 403 signed url expired", rec.Code, rec.Body.String())
		}
	})

	t.Run("keeps public and external URLs unsigned and missing files unsigned", func(t *testing.T) {
		pubURL := cdnBase + "/files/" + minePublic
		if got, err := urls.SignForBusiness(ctx, businessA, pubURL); err != nil || got != pubURL {
			t.Fatalf("public file = %q, %v; want %q", got, err, pubURL)
		}
		ext := "https://example.test/doc.pdf"
		if got, err := urls.SignForBusiness(ctx, businessA, ext); err != nil || got != ext {
			t.Fatalf("external url = %q, %v; want %q", got, err, ext)
		}
		missingURL := cdnBase + "/files/" + missing
		if got, err := urls.SignForBusiness(ctx, businessA, missingURL); err != nil || got != missingURL {
			t.Fatalf("missing file = %q, %v; want unsigned %q", got, err, missingURL)
		}
	})
}
