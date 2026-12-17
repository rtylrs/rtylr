package application

import (
	"encoding/json"
	"fmt"
	"strings"
	"testing"
)

func TestNormalizeToolInputCanonicalizesAliasesAndWriteWrappers(t *testing.T) {
	got := NormalizeToolInput("crm.create_customer", map[string]any{
		"firstName": "Ada",
		"fields":    map[string]any{"lastName": "Lovelace"},
	})
	if got["first_name"] != "Ada" || got["last_name"] != "Lovelace" {
		t.Fatalf("normalized input = %#v", got)
	}
}

func TestSanitizeToolOutputRedactsSecretsAndBoundsLargePayloads(t *testing.T) {
	got := SanitizeToolOutput(map[string]any{
		"customer": map[string]any{"name": "Ada", "access_token": "secret"},
	})
	customer, ok := got["customer"].(map[string]any)
	if !ok || customer["access_token"] != "[redacted]" {
		t.Fatalf("secret was not redacted: %#v", got)
	}
	large := SanitizeToolOutput(map[string]any{"rows": strings.Repeat("x", MaxToolOutputBytes+100)})
	if large["truncated"] != true || !strings.HasPrefix(large["rows"].(string), "xxxx") {
		t.Fatalf("large output was not shortened: %#v", large)
	}
	encoded, err := json.Marshal(large)
	if err != nil || len(encoded) > MaxToolOutputBytes {
		t.Fatalf("shortened output is %d bytes", len(encoded))
	}
}

func TestSanitizeToolOutputKeepsTheStartOfLongListsAndPages(t *testing.T) {
	rows := make([]map[string]any, 500)
	for i := range rows {
		rows[i] = map[string]any{"name": fmt.Sprintf("customer %d", i), "notes": strings.Repeat("ب", 200)}
	}
	got := SanitizeToolOutput(map[string]any{"customers": rows, "total": 500})
	list, ok := got["customers"].([]any)
	if !ok || len(list) < 6 || got["total"] != 500.0 || got["truncated"] != true {
		t.Fatalf("list output = %#v", got)
	}
	if first := list[0].(map[string]any); first["name"] != "customer 0" {
		t.Fatalf("first row = %#v", first)
	}
	if last, _ := list[len(list)-1].(string); !strings.Contains(last, "more not shown") {
		t.Fatalf("missing the omitted-count marker: %#v", list[len(list)-1])
	}
}

// Every wrapper a model puts around a write's fields comes off, and leaves
// nothing behind for the prompt to show.
func TestNormalizeToolInputTakesWriteWrappersOff(t *testing.T) {
	want := map[string]any{"title": "Call", "due_date": "2027-01-31"}
	fields := map[string]any{"title": "Call", "dueDate": "2027-01-31"}
	for _, wrapper := range []string{"input", "fields", "data", "payload", "record"} {
		for name, input := range map[string]map[string]any{
			"wrapped":       {wrapper: fields},
			"wrapped twice": {wrapper: map[string]any{wrapper: fields}},
			"top key wins":  {"title": "Call", wrapper: map[string]any{"title": "Other", "dueDate": "2027-01-31"}},
		} {
			got := NormalizeToolInput("flow.create_task", input)
			if fmt.Sprint(got) != fmt.Sprint(want) {
				t.Errorf("%s, %s: %v, want %v", wrapper, name, got, want)
			}
			if again := NormalizeToolInput("flow.create_task", got); fmt.Sprint(again) != fmt.Sprint(got) {
				t.Errorf("%s, %s: a second pass changed it to %v", wrapper, name, again)
			}
		}
	}
	read := NormalizeToolInput("documents.map_form_fields", map[string]any{"fields": []any{"a"}, "input": map[string]any{"x": 1}})
	if len(read) != 2 {
		t.Errorf("a read lost a field of its own: %v", read)
	}
}

// Taking a wrapper off is only safe while no write tool has a field of that
// name.
func TestNoWriteToolHasAFieldNamedLikeAWrapper(t *testing.T) {
	for _, tool := range ToolsForMode(ModeAgent) {
		if tool.Scope != "write" || tool.InputHint == genericInputHint(tool) {
			continue
		}
		var hint map[string]json.RawMessage
		if json.Unmarshal([]byte(tool.InputHint), &hint) != nil {
			continue
		}
		for _, wrapper := range toolInputWrappers {
			if _, ok := hint[wrapper]; ok && tool.InputHint != writeInputHint(tool) {
				t.Errorf("%s has a field called %q", tool.Name, wrapper)
			}
		}
	}
}
