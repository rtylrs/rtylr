package infrastructure

import (
	"testing"

	"github.com/voxire/onion/internal/modules/organization/user/internal/domain"
)

func avatarColor(c int32) *int32 { return &c }

// The stored form is read back from rows written before the avatar's JSON
// moved out of the domain, so these strings must not change.
func TestEncodeAvatarKeepsTheStoredForm(t *testing.T) {
	cases := []struct {
		avatar domain.Avatar
		want   string
	}{
		{domain.Avatar{Kind: "initials", Color: avatarColor(4)}, `{"kind":"initials","color":4}`},
		{domain.Avatar{Kind: "emoji", Emoji: "🗿", Color: avatarColor(2)}, `{"kind":"emoji","color":2,"emoji":"🗿"}`},
		{domain.Avatar{Kind: "illustrated", Style: "lorelei", Seed: "a"}, `{"kind":"illustrated","style":"lorelei","seed":"a"}`},
		{domain.Avatar{Kind: "photo", URL: "https://api.voxire.com/a.png"}, `{"kind":"photo","url":"https://api.voxire.com/a.png"}`},
	}
	for _, tc := range cases {
		got, err := encodeAvatar(tc.avatar)
		if err != nil {
			t.Fatal(err)
		}
		if got != tc.want {
			t.Errorf("encodeAvatar(%+v) = %s, want %s", tc.avatar, got, tc.want)
		}
		back := decodeAvatar(got)
		if back == nil || !sameAvatar(*back, tc.avatar) {
			t.Errorf("decodeAvatar(%s) = %+v, want %+v", got, back, tc.avatar)
		}
	}
}

// Storage never holds fields that do not belong to the avatar's kind, even
// when the repository is called directly with a stray one.
func TestEncodeAvatarStoresOnlyTheKindsFields(t *testing.T) {
	got, err := encodeAvatar(domain.Avatar{Kind: "initials", Color: avatarColor(4), URL: "https://x", Emoji: "😀"})
	if err != nil {
		t.Fatal(err)
	}
	if got != `{"kind":"initials","color":4}` {
		t.Fatalf("stored %s", got)
	}
}

func TestDecodeAvatarReadsNothingFromAnEmptyOrCorruptValue(t *testing.T) {
	if decodeAvatar("") != nil {
		t.Fatal("empty decoded to an avatar")
	}
	if decodeAvatar("{not json") != nil {
		t.Fatal("corrupt JSON decoded to an avatar")
	}
}

func sameAvatar(a, b domain.Avatar) bool {
	colorsMatch := (a.Color == nil && b.Color == nil) || (a.Color != nil && b.Color != nil && *a.Color == *b.Color)
	return colorsMatch && a.Kind == b.Kind && a.URL == b.URL && a.Style == b.Style && a.Seed == b.Seed && a.Emoji == b.Emoji
}
