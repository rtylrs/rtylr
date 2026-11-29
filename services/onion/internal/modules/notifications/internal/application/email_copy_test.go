package application

import (
	"testing"

	"github.com/voxire/onion/internal/modules/notifications/internal/domain"
)

func TestFollowerAndKeywordSentences(t *testing.T) {
	cases := []struct {
		lang, eventType, title, body, want string
	}{
		{"en", "flow.task.keyword", "fridge", "The fridge is warm", "Rana wrote “fridge” in Order stock"},
		{"en", "flow.task.reassigned", "Task reassigned", "Karim Saleh", "Rana gave Order stock to Karim Saleh"},
		{"en", "flow.task.due_changed", "Due date changed", "2026-12-04", "Rana moved the due date of Order stock to Dec 4"},
		{"en", "flow.task.due_changed", "Due date changed", "", "Rana removed the due date of Order stock"},
		{"fr", "flow.task.due_changed", "Due date changed", "2026-12-04", "Rana a déplacé l’échéance de Order stock au 4 déc."},
		{"ar", "flow.task.due_changed", "Due date changed", "2026-12-04", "تغيير موعد Order stock إلى 4 ديسمبر من Rana"},
	}
	for _, tc := range cases {
		_, plain := copyFor(tc.lang).sentence(tc.eventType, tc.title, tc.body, 7, "Rana", "Order stock")
		if plain != tc.want {
			t.Errorf("%s %s: %q, want %q", tc.lang, tc.eventType, plain, tc.want)
		}
	}
	if quote("flow.task.keyword", "The fridge is warm") != "The fridge is warm" {
		t.Error("a keyword email leaves out the comment")
	}
}

func TestEveryCatalogueEventHasALabel(t *testing.T) {
	for lang, c := range emailCopies {
		for _, event := range domain.Catalog {
			if c.events[event.Type] == "" {
				t.Errorf("%s has no label for %s", lang, event.Type)
			}
		}
	}
}
