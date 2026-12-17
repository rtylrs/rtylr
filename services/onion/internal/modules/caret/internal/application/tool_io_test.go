package application

import (
	"encoding/json"
	"fmt"
	"slices"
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
}

// A lookup loses its wrappers too, except where it has a field of that name.
func TestNormalizeToolInputTakesReadWrappersOff(t *testing.T) {
	want := map[string]any{"assignee_id": "me", "page": 2.0}
	for _, wrapper := range toolInputWrappers {
		got := NormalizeToolInput("flow.list_tasks", map[string]any{wrapper: map[string]any{"assigneeId": "me", "page": 2.0}})
		if fmt.Sprint(got) != fmt.Sprint(want) {
			t.Errorf("%s: %v, want %v", wrapper, got, want)
		}
	}

	form := []any{map[string]any{"label": "Phone"}}
	for _, tc := range []struct {
		tool        string
		input, want map[string]any
	}{
		{"documents.map_form_fields", map[string]any{"document": "Phone: 1", "fields": form}, map[string]any{"document": "Phone: 1", "fields": form}},
		{"documents.map_form_fields", map[string]any{"input": map[string]any{"document": "Phone: 1", "fields": form}}, map[string]any{"document": "Phone: 1", "fields": form}},
		{"documents.map_form_fields", map[string]any{"fields": map[string]any{"label": "Phone"}}, map[string]any{"fields": map[string]any{"label": "Phone"}}},
		{"utilities.statistics", map[string]any{"data": []any{1.0, 2.0}}, map[string]any{"data": []any{1.0, 2.0}}},
		{"utilities.statistics", map[string]any{"data": map[string]any{"a": 1.0}}, map[string]any{"data": map[string]any{"a": 1.0}}},
		{"web.search", map[string]any{"query": "a", "input": "b"}, map[string]any{"query": "a", "input": "b"}},
	} {
		if got := NormalizeToolInput(tc.tool, tc.input); fmt.Sprint(got) != fmt.Sprint(tc.want) {
			t.Errorf("%s: %v, want %v", tc.tool, got, tc.want)
		}
	}
}

// Taking a wrapper off is only safe while the tool has no field of that name.
// For a write that is never so: what a person allows has to be what runs. A
// lookup that has one is listed in toolFieldsNamedLikeWrappers, and keeps it.
func TestNoToolHasAFieldNamedLikeAWrapper(t *testing.T) {
	checked := map[string]int{}
	for _, tool := range CoreTools {
		tool = enrichToolDefinition(tool)
		fields := hintFields(tool.InputHint)
		if len(fields) == 0 && strings.Trim(tool.InputHint, "{} ") != "" {
			t.Errorf("%s: no fields read from %s", tool.Name, tool.InputHint)
		}
		checked[tool.Scope]++
		for _, wrapper := range toolInputWrappers {
			if !slices.Contains(fields, wrapper) {
				continue
			}
			// The general hint for a write shows the wrapper itself.
			placeholder := tool.Scope == "write" && wrapper == "fields" && strings.Contains(tool.InputHint, `"fields":{...`)
			if !placeholder && (tool.Scope == "write" || toolFieldsNamedLikeWrappers[tool.Name] != wrapper) {
				t.Errorf("%s has a field called %q, which would be taken for a wrapper", tool.Name, wrapper)
			}
		}
	}
	if checked["write"] == 0 || checked["read"] == 0 {
		t.Fatalf("checked %v", checked)
	}
	for name := range toolFieldsNamedLikeWrappers {
		if tool, ok := ToolByName(name); !ok || tool.Scope == "write" {
			t.Errorf("%s: only a registered lookup may keep such a field", name)
		}
	}
}

// hintFields lists the top-level field names of an input hint. A hint only
// looks like JSON, its values are often bare words.
func hintFields(hint string) []string {
	var fields []string
	depth := 0
	for i := 0; i < len(hint); i++ {
		switch hint[i] {
		case '{', '[':
			depth++
		case '}', ']':
			depth--
		case '"':
			end := i + 1
			for end < len(hint) && hint[end] != '"' {
				if hint[end] == '\\' {
					end++
				}
				end++
			}
			if depth == 1 && end+1 < len(hint) && hint[end+1] == ':' {
				fields = append(fields, hint[i+1:end])
			}
			i = end
		}
	}
	return fields
}
