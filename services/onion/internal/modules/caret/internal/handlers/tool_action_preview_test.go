package handlers

import (
	"testing"

	echoapp "github.com/voxire/onion/internal/modules/caret/internal/application"
)

// Text in a prompt is shown as it is, between marks it cannot contain.
func TestToolPromptKeepsQuotedTextApart(t *testing.T) {
	for _, tc := range []struct {
		tool  string
		input map[string]any
		want  string
	}{
		{"crm.create_customer", map[string]any{"name": "Ann Lee"}, `I am about to create a customer: name "Ann Lee". Confirm before I make any changes.`},
		{"crm.create_customer", map[string]any{"name": `Ann "Nan" Lee`}, `I am about to create a customer: name «Ann "Nan" Lee». Confirm before I make any changes.`},
		{"crm.create_customer", map[string]any{"notes": `Share C:\menus`}, `I am about to create a customer: notes "Share C:\menus". Confirm before I make any changes.`},
		{"buddy.create_routine", map[string]any{"name": `The "late" list`, "every_minutes": 60.0}, `I'll set up a routine called «The "late" list», every hour. It runs on its own and posts in your Buddy chat.`},
		{"buddy.create_routine", map[string]any{"name": "Gym", "first_run_at": "2026-10-30T20:30:00+03:00"}, `I'll set up a routine called "Gym", starting 2026-10-30T20:30:00+03:00. It runs on its own and posts in your Buddy chat.`},
		{"buddy.create_routine", map[string]any{"name": "Gym", "first_run_at": "tomorrow"}, `I'll set up a routine called "Gym", starting "tomorrow". It runs on its own and posts in your Buddy chat.`},
	} {
		tool, ok := echoapp.ToolByName(tc.tool)
		if !ok {
			t.Fatalf("no tool %s", tc.tool)
		}
		if got := buildToolActionPreview(tool, tc.input); got != tc.want {
			t.Errorf("prompt:\n got %s\nwant %s", got, tc.want)
		}
	}
}
