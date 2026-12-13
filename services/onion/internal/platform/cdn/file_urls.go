package cdn

import (
	"context"
	"database/sql"
	"strings"

	"github.com/google/uuid"
)

// FileURLs checks a link that another module stores for an upload, such as a
// receipt photo on a POS Register entry, so it can only point at a file the
// same business uploaded here.
type FileURLs struct {
	db     *sql.DB
	prefix string
}

// NewFileURLs takes the public base URL uploads are returned under, as in
// CDN_BASE_URL. With no base URL every link is refused.
func NewFileURLs(db *sql.DB, baseURL string) *FileURLs {
	prefix := ""
	if base := strings.TrimRight(baseURL, "/"); base != "" {
		prefix = base + "/files/"
	}
	return &FileURLs{db: db, prefix: prefix}
}

// BelongsTo reports whether rawURL is exactly the link an upload returned,
// {base}/files/{uuid}, for a file businessID uploaded.
func (f *FileURLs) BelongsTo(ctx context.Context, businessID int64, rawURL string) (bool, error) {
	if f == nil || f.prefix == "" || !strings.HasPrefix(rawURL, f.prefix) {
		return false, nil
	}
	fileUUID := strings.TrimPrefix(rawURL, f.prefix)
	if parsed, err := uuid.Parse(fileUUID); err != nil || parsed.String() != fileUUID {
		return false, nil
	}
	return ownsFileUUID(ctx, f.db, businessID, fileUUID)
}
