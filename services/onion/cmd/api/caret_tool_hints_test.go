package main

import (
	"regexp"
	"strings"
	"testing"
)

// "branch_id is required", "invalid run_id: value is required" and
// "timesheet_id or employee_id with period_start is required" name the field first.
var requiredField = regexp.MustCompile(`^(?:invalid )?([a-z]+(?:_[a-z]+)*)\b.* required`)

// A lookup that refuses a call because a field is missing must have told the
// model about that field. Every lookup is called as its hint says at the least,
// then with what it asked for, until it has no more to ask.
func TestEveryLookupNamesTheFieldsItNeeds(t *testing.T) {
	c := newCaretRoutes(t)
	var list struct {
		Tools []struct {
			Name      string `json:"name"`
			Scope     string `json:"scope"`
			InputHint string `json:"input_hint"`
		} `json:"tools"`
	}
	c.read("/caret/tools?mode=agent", &list)
	hints, inputs := map[string]string{}, map[string]map[string]any{}
	for _, tool := range list.Tools {
		module, _, _ := strings.Cut(tool.Name, ".")
		switch module {
		case "pos", "flow", "erp", "hr", "finance", "crm", "loyalty", "store", "support", "booking", "insights":
			if tool.Scope == "read" {
				hints[tool.Name], inputs[tool.Name] = tool.InputHint, map[string]any{}
				if strings.Contains(tool.InputHint, `"id"`) {
					inputs[tool.Name]["id"] = 1
				}
			}
		}
	}
	if len(inputs) < 100 {
		t.Fatalf("only %d lookups", len(inputs))
	}
	for round := 0; round < 4 && len(inputs) > 0; round++ {
		var names []string
		for name := range inputs {
			names = append(names, name)
		}
		for len(names) > 0 {
			n := min(16, len(names))
			batch := names[:n]
			names = names[n:]
			// One person may ask five times a minute.
			c.seedOwner()
			var reply strings.Builder
			for _, name := range batch {
				reply.WriteString(caretMarker(name, inputs[name]))
			}
			c.script = []string{reply.String()}
			asked := map[string]string{}
			for _, event := range c.ask("Here it is.") {
				if event.Type == "tool_call" {
					asked[event.BlockID] = event.Name
				}
				name := asked[event.BlockID]
				if event.Type != "tool_result" || name == "" {
					continue
				}
				missing := requiredField.FindStringSubmatch(event.Error)
				if missing == nil {
					delete(inputs, name)
					continue
				}
				field := missing[1]
				if !strings.Contains(hints[name], `"`+field+`"`) {
					t.Errorf("%s needs %s, but its hint is %s (%s)", name, field, hints[name], event.Error)
				}
				inputs[name][field] = 1
			}
		}
	}
	for name, input := range inputs {
		t.Errorf("%s still refuses %v", name, input)
	}
}
