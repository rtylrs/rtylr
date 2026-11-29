package api

import (
	"testing"

	"github.com/voxire/onion/internal/modules/notifications/internal/domain"
)

func TestDisplayBodyFallsBackToTheSubject(t *testing.T) {
	for name, tc := range map[string]struct {
		notification domain.Notification
		want         string
	}{
		"body wins":           {domain.Notification{Body: "Due Friday", SubjectTitle: "Fix the till"}, "Due Friday"},
		"subject stands in":   {domain.Notification{SubjectTitle: "Order winter stock"}, "Order winter stock"},
		"neither stays empty": {domain.Notification{}, ""},
	} {
		if got := displayBody(tc.notification); got != tc.want {
			t.Errorf("%s: displayBody = %q, want %q", name, got, tc.want)
		}
	}
}
