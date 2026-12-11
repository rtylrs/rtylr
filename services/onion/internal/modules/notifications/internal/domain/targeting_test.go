package domain

import "testing"

func TestDirectEvents(t *testing.T) {
	for eventType, want := range map[string]bool{
		"flow.task.assigned": true, "flow.task.mentioned": true, "flow.task.keyword": false,
		"flow.task.commented": false, "hr.leave.assigned": true,
	} {
		if got := Direct(eventType); got != want {
			t.Errorf("Direct(%q) = %v, want %v", eventType, got, want)
		}
	}
}

func TestNormalizeKeyword(t *testing.T) {
	for raw, want := range map[string]string{"  walk-in   fridge ": "walk-in fridge", "ok": "ok", "x": "", "": ""} {
		got, ok := NormalizeKeyword(raw)
		if got != want || ok != (want != "") {
			t.Errorf("NormalizeKeyword(%q) = %q, %v", raw, got, ok)
		}
	}
}
