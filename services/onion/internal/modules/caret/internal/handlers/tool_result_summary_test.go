package handlers

import (
	"strings"
	"testing"
)

func TestSummarizeToolResultUsesCollectionCountAndFirstItem(t *testing.T) {
	got := summarizeToolResult("crm.list_customers", nil, map[string]any{
		"customers": []any{
			map[string]any{"first_name": "Maya", "last_name": "Khoury"},
			map[string]any{"first_name": "Rami", "last_name": "Haddad"},
		},
	}, "success", "")

	if got != "Found 2 customers. First: Maya Khoury." {
		t.Fatalf("unexpected summary: %q", got)
	}
}

func TestSummarizeToolResultKeepsErrorsBusinessReadable(t *testing.T) {
	got := summarizeToolResult("store.get_product", nil, nil, "error", "product not found")

	if !strings.Contains(got, "Could not check product") || !strings.Contains(got, "product not found") {
		t.Fatalf("unexpected error summary: %q", got)
	}
}

func TestOneResultIsNotCountedInThePlural(t *testing.T) {
	one := []any{map[string]any{"name": "First"}}
	for _, tc := range []struct {
		name   string
		output map[string]any
		want   string
	}{
		{"flow.list_tasks", map[string]any{"tasks": one}, "Found 1 task. First: First."},
		{"erp.list_categories", map[string]any{"categories": one}, "Found 1 category. First: First."},
		{"flow.list_tasks", map[string]any{"tasks": one, "total": 3, "has_more": true}, "Found 3 tasks, 1 shown. First: First."},
		{"crm.list_campaigns", map[string]any{"total": 1}, "Found 1 campaign."},
		{"hr.get_setup_status", map[string]any{"total": 1}, "Found 1 setup status."},
		{"analytics.query", map[string]any{"row_count": 1}, "Returned 1 result row."},
		{"analytics.query", map[string]any{"row_count": 2}, "Returned 2 result rows."},
	} {
		if got := summarizeToolResult(tc.name, nil, tc.output, "success", ""); got != tc.want {
			t.Errorf("%s: %q, want %q", tc.name, got, tc.want)
		}
	}
}
