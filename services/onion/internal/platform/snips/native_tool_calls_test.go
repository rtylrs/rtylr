package snips

import (
	"reflect"
	"testing"
)

// The markup DeepSeek wrote in a live chat instead of a <tool> marker.
const nativeLayoutCall = "<｜DSML｜function_calls>\n<｜DSML｜invoke name=\"portal.layout\">\n\n</｜DSML｜invoke>\n</｜DSML｜function_calls>"

func TestParseNativeToolCallsReadsDeepSeekMarkup(t *testing.T) {
	text := "<｜DSML｜function_calls>\n" +
		"<｜DSML｜invoke name=\"portal.customize\">\n" +
		"<｜DSML｜parameter name=\"area\" string=\"true\">rail</｜DSML｜parameter>\n" +
		"<｜DSML｜parameter name=\"moves\" string=\"false\">[{\"id\":\"profile\",\"group\":\"top\",\"position\":\"first\"}]</｜DSML｜parameter>\n" +
		"</｜DSML｜invoke>\n" +
		"<｜DSML｜invoke name=\"portal.layout\">\n</｜DSML｜invoke>\n" +
		"</｜DSML｜function_calls>"
	calls, end, ok := ParseNativeToolCalls(text+" after", false)
	if !ok || end != len(text) {
		t.Fatalf("ok = %v, end = %d, want %d", ok, end, len(text))
	}
	want := []NativeToolCall{
		{Name: "portal.customize", Input: map[string]any{
			"area":  "rail",
			"moves": []any{map[string]any{"id": "profile", "group": "top", "position": "first"}},
		}},
		{Name: "portal.layout", Input: map[string]any{}},
	}
	if !reflect.DeepEqual(calls, want) {
		t.Fatalf("calls = %#v", calls)
	}
}

func TestParseNativeToolCallsWaitsForTheWholeBlock(t *testing.T) {
	partial := nativeLayoutCall[:len(nativeLayoutCall)-10]
	if _, _, ok := ParseNativeToolCalls(partial, false); ok {
		t.Fatal("parsed a block that is still arriving")
	}
	// The reply ended before the block closed: the finished invoke still runs.
	calls, end, ok := ParseNativeToolCalls(partial, true)
	if !ok || end != len(partial) || len(calls) != 1 || calls[0].Name != "portal.layout" {
		t.Fatalf("calls = %v, end = %d, ok = %v", calls, end, ok)
	}
}

// A tag cut off before its ">" drops alone; what follows it is kept.
func TestParseNativeToolCallsKeepsTextAfterABrokenTag(t *testing.T) {
	_, end, ok := ParseNativeToolCalls("<｜DSML｜ and then the answer", true)
	if !ok || end != len("<｜DSML｜") {
		t.Fatalf("end = %d, ok = %v", end, ok)
	}
}

func TestParseNativeToolCallsAcceptsPlainBars(t *testing.T) {
	calls, _, ok := ParseNativeToolCalls(`<|DSML|tool_calls><|DSML|invoke name="portal.restore_default"><|DSML|parameter name="area" string="true">all</|DSML|parameter></|DSML|invoke></|DSML|tool_calls>`, false)
	if !ok || len(calls) != 1 || calls[0].Name != "portal.restore_default" || calls[0].Input["area"] != "all" {
		t.Fatalf("calls = %v, ok = %v", calls, ok)
	}
}

func TestStripNativeToolCallsKeepsTheProse(t *testing.T) {
	got := StripNativeToolCalls("Checking your layout.\n\n" + nativeLayoutCall + "\nDone.")
	if got != "Checking your layout.\n\n\nDone." {
		t.Fatalf("got %q", got)
	}
}

// What two live chats showed as their answer: two bars on each side, once with
// spaces between them, and a call with its fields in an object of their own.
const (
	doubledBarsCall = "<｜｜DSML｜｜ calls>\n<｜｜DSML｜｜ invoke name=\"flow.list_tasks\">\n" +
		"<｜｜DSML｜｜ parameter name=\"assignee_id\" string=\"true\">me</｜｜DSML｜｜ parameter>\n" +
		"<｜｜DSML｜｜ parameter name=\"active_only\" string=\"false\">true</｜｜DSML｜｜ parameter>\n" +
		"<｜｜DSML｜｜ parameter name=\"limit\" string=\"false\">1</｜｜DSML｜｜ parameter>\n" +
		"<｜｜DSML｜｜ parameter name=\"page\" string=\"false\">1</｜｜DSML｜｜ parameter>\n" +
		"</｜｜DSML｜｜ invoke>\n</｜｜DSML｜｜ calls>"
	spacedBarsCall = "< | | DSML | | calls>\n< | | DSML | | invoke name=\"business.find\">\n" +
		"< | | DSML | | parameter name=\"input\" string=\"false\">{\"query\": \"[coworker test] bin check\"}</ | | DSML | | parameter>\n" +
		"</ | | DSML | | invoke>\n</ | | DSML | | calls>"
)

func TestParseNativeToolCallsAcceptsMoreThanOneBar(t *testing.T) {
	for markup, want := range map[string]NativeToolCall{
		doubledBarsCall: {Name: "flow.list_tasks", Input: map[string]any{"assignee_id": "me", "active_only": true, "limit": 1.0, "page": 1.0}},
		spacedBarsCall:  {Name: "business.find", Input: map[string]any{"input": map[string]any{"query": "[coworker test] bin check"}}},
	} {
		if start := NativeToolCallStart("Let me look.\n" + markup); start != len("Let me look.\n") {
			t.Errorf("start = %d for %q", start, markup)
		}
		calls, end, ok := ParseNativeToolCalls(markup+" after", false)
		if !ok || end != len(markup) || !reflect.DeepEqual(calls, []NativeToolCall{want}) {
			t.Errorf("calls = %#v, end = %d of %d, ok = %v", calls, end, len(markup), ok)
		}
		if got := StripNativeToolCalls("Before " + markup + "after"); got != "Before after" {
			t.Errorf("stripped = %q", got)
		}
	}
}
