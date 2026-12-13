package cdn

import (
	"context"
	"testing"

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
