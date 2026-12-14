package cdn

import (
	"context"
	"database/sql"
	"net/url"
	"strconv"
	"strings"
	"time"

	"github.com/google/uuid"
)

var knownCDNHosts = map[string]bool{
	"api.voxire.com": true,
	"api.voxire.dev": true,
	"cdn.voxire.com": true,
	"cdn.voxire.dev": true,
}

// FileURLs checks and signs links that other modules store for CDN uploads,
// keeping stored rows canonical while handing browsers time-limited signed
// delivery links scoped to the owning business.
type FileURLs struct {
	db            *sql.DB
	baseURL       string
	baseHost      string
	prefix        string
	signingSecret string
	now           func() time.Time
}

// NewFileURLs takes the public base URL uploads are returned under, as in
// CDN_BASE_URL. With no base URL every link is refused.
func NewFileURLs(db *sql.DB, baseURL string) *FileURLs {
	base := strings.TrimRight(strings.TrimSpace(baseURL), "/")
	prefix := ""
	baseHost := ""
	if base != "" {
		prefix = base + "/files/"
		if parsed, err := url.Parse(base); err == nil {
			baseHost = strings.ToLower(hostnameOnly(parsed.Host))
		}
	}
	return &FileURLs{
		db:       db,
		baseURL:  base,
		baseHost: baseHost,
		prefix:   prefix,
		now:      time.Now,
	}
}

// WithSigningSecret sets the HMAC secret used for signed delivery links.
// When empty, signing falls back to the app JWT secret just like CDN does.
func (f *FileURLs) WithSigningSecret(secret string) *FileURLs {
	if f == nil {
		return nil
	}
	f.signingSecret = strings.TrimSpace(secret)
	return f
}

func (f *FileURLs) secret() string {
	if f == nil {
		return ""
	}
	if f.signingSecret != "" {
		return f.signingSecret
	}
	return uploadJWTSecret()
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

// IsCDNFileURL reports whether rawURL addresses a file stored on this CDN
// (current host, a legacy Voxire CDN host, or a relative /files/{uuid} path).
func (f *FileURLs) IsCDNFileURL(rawURL string) bool {
	_, ok := f.extractFileUUID(rawURL)
	return ok
}

// CanonicalURL strips delivery signatures and rewrites legacy CDN hosts or
// relative /files/{uuid} paths to {base}/files/{uuid} before persistence.
// Non-CDN URLs are returned unchanged.
func (f *FileURLs) CanonicalURL(rawURL string) string {
	trimmed := strings.TrimSpace(rawURL)
	if f == nil || trimmed == "" || f.baseURL == "" {
		return trimmed
	}
	fileUUID, ok := f.extractFileUUID(trimmed)
	if !ok {
		return trimmed
	}
	return f.baseURL + "/files/" + fileUUID
}

// SignForBusiness turns a stored CDN file link into a signed delivery URL for
// businessID. Public files return their canonical unsigned link; non-CDN links
// are returned untouched. A private file owned by another business is refused
// and returns an empty string so cross-tenant files are never exposed.
func (f *FileURLs) SignForBusiness(ctx context.Context, businessID int64, rawURL string) (string, error) {
	trimmed := strings.TrimSpace(rawURL)
	if f == nil || trimmed == "" {
		return trimmed, nil
	}
	fileUUID, ok := f.extractFileUUID(trimmed)
	if !ok {
		return trimmed, nil
	}
	if f.baseURL == "" || f.db == nil {
		return trimmed, nil
	}

	canonical := f.baseURL + "/files/" + fileUUID
	info, err := lookupFileAccess(ctx, f.db, fileUUID)
	if err != nil {
		return "", err
	}
	if !info.found {
		return canonical, nil
	}
	if info.isPublic {
		return canonical, nil
	}
	if !info.businessID.Valid || info.businessID.Int64 <= 0 {
		// Legacy row without tenant attribution stays unsigned so delivery
		// continues to return 404 rather than leaking across tenants.
		return canonical, nil
	}
	if info.businessID.Int64 != businessID {
		return "", nil
	}

	secret := f.secret()
	if secret == "" {
		return canonical, nil
	}
	return f.signFilePath(fileUUID, deliveryWindowExpiry(f.currentTime()), secret), nil
}

func (f *FileURLs) currentTime() time.Time {
	if f != nil && f.now != nil {
		return f.now()
	}
	return time.Now()
}

// deliveryWindowExpiry rounds expiry to the end of the next whole clock hour,
// matching the Portal's windowExpiry so repeat reads within the same hour yield
// the exact same cacheable URL (valid 1 to 2 hours).
func deliveryWindowExpiry(now time.Time) int64 {
	const hourSeconds int64 = 3600
	return (now.Unix()/hourSeconds + 2) * hourSeconds
}

func (f *FileURLs) signFilePath(fileUUID string, expiresAt int64, secret string) string {
	path := "/files/" + fileUUID
	q := url.Values{}
	q.Set("expires", strconv.FormatInt(expiresAt, 10))
	q.Set("sig", signDeliveryPath(secret, path, q))
	return f.baseURL + path + "?" + q.Encode()
}

func (f *FileURLs) extractFileUUID(rawURL string) (string, bool) {
	trimmed := strings.TrimSpace(rawURL)
	if trimmed == "" {
		return "", false
	}
	parsed, err := url.Parse(trimmed)
	if err != nil {
		return "", false
	}
	if parsed.IsAbs() {
		if parsed.Scheme != "http" && parsed.Scheme != "https" {
			return "", false
		}
		host := strings.ToLower(hostnameOnly(parsed.Host))
		if host == "" {
			return "", false
		}
		if (f == nil || f.baseHost == "" || host != f.baseHost) && !knownCDNHosts[host] {
			return "", false
		}
	}
	const filesPrefix = "/files/"
	if !strings.HasPrefix(parsed.Path, filesPrefix) {
		return "", false
	}
	fileUUID := strings.TrimPrefix(parsed.Path, filesPrefix)
	if fileUUID == "" || strings.Contains(fileUUID, "/") {
		return "", false
	}
	valid, err := uuid.Parse(fileUUID)
	if err != nil || valid.String() != fileUUID {
		return "", false
	}
	return fileUUID, true
}
