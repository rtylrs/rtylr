package infrastructure

import (
	"encoding/json"
	"strings"

	"github.com/voxire/onion/internal/modules/organization/user/internal/domain"
)

// storedAvatar is the JSON shape of users.avatar. Field names and order are
// the stored form, so rows written earlier keep decoding.
type storedAvatar struct {
	Kind  string `json:"kind"`
	URL   string `json:"url,omitempty"`
	Style string `json:"style,omitempty"`
	Seed  string `json:"seed,omitempty"`
	Color *int32 `json:"color,omitempty"`
	Emoji string `json:"emoji,omitempty"`
}

// encodeAvatar stores only the fields that belong to the avatar's kind, so
// the stored form holds no stray fields whoever calls the repository.
func encodeAvatar(a domain.Avatar) (string, error) {
	b, err := json.Marshal(storedAvatar(a.Normalized()))
	return string(b), err
}

// decodeAvatar returns nil for an empty or unreadable value. Whether the
// avatar is still valid is the domain's call, not storage's.
func decodeAvatar(stored string) *domain.Avatar {
	if strings.TrimSpace(stored) == "" {
		return nil
	}
	var s storedAvatar
	if err := json.Unmarshal([]byte(stored), &s); err != nil {
		return nil
	}
	a := domain.Avatar(s)
	return &a
}
