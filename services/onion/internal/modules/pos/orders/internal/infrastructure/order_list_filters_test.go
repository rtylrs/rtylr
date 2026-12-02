package infrastructure

import (
	"reflect"
	"strings"
	"testing"

	sq "github.com/Masterminds/squirrel"
)

func buildOrderListQuery(t *testing.T, status, search string) (string, []any) {
	t.Helper()
	builder := applyPOSOrderListFilters(sq.Select("o.id").From("pos_orders o"), 0, status, "", "", search)
	query, args, err := builder.PlaceholderFormat(sq.Question).ToSql()
	if err != nil {
		t.Fatalf("build query: %v", err)
	}
	return query, args
}

// The POS Orders page asks for its Active and Past views in one request each
// ("pending,confirmed,preparing,ready"), so the filter must match any of them.
func TestOrderListStatusFilterMatchesEveryListedStatus(t *testing.T) {
	query, args := buildOrderListQuery(t, " served, paid,,cancelled ", "")
	if !strings.Contains(query, "o.status IN (?,?,?)") {
		t.Fatalf("expected an IN filter over three statuses, got %q", query)
	}
	if want := []any{"served", "paid", "cancelled"}; !reflect.DeepEqual(args, want) {
		t.Fatalf("args = %v, want %v", args, want)
	}
}

// A single status keeps the plain equality the sidebar counts already use.
func TestOrderListStatusFilterKeepsASingleStatus(t *testing.T) {
	query, args := buildOrderListQuery(t, "pending", "")
	if !strings.Contains(query, "o.status = ?") {
		t.Fatalf("expected an equality filter, got %q", query)
	}
	if want := []any{"pending"}; !reflect.DeepEqual(args, want) {
		t.Fatalf("args = %v, want %v", args, want)
	}
}

// The Orders page titles a card "#4" for ORD-20261202-0004, so staff search by
// that number; full-text search cannot find it.
func TestOrderListSearchMatchesTheShortOrderNumber(t *testing.T) {
	for _, search := range []string{"4", "#4", "0004", " #04 "} {
		query, args := buildOrderListQuery(t, "", search)
		if !strings.Contains(query, "o.order_number LIKE ?") {
			t.Fatalf("search %q: expected a short number match, got %q", search, query)
		}
		if got := args[len(args)-1]; got != "%-0004" {
			t.Fatalf("search %q: pattern = %v, want %%-0004", search, got)
		}
	}

	_, args := buildOrderListQuery(t, "", "10004")
	if got := args[len(args)-1]; got != "%-10004" {
		t.Fatalf("five digit sequence: pattern = %v, want %%-10004", got)
	}
}

func TestOrderListSearchKeepsFullNumberAndTextMatches(t *testing.T) {
	query, args := buildOrderListQuery(t, "", "ORD-20261202-0004")
	if strings.Contains(query, "LIKE") {
		t.Fatalf("a full number is not a short number, got %q", query)
	}
	if !strings.Contains(query, "o.order_number = ? OR MATCH(") {
		t.Fatalf("expected exact and full-text matches, got %q", query)
	}
	if want := []any{"ORD-20261202-0004", "+ord* +20261202* +0004*"}; !reflect.DeepEqual(args, want) {
		t.Fatalf("args = %v, want %v", args, want)
	}

	for _, search := range []string{"0", "#", "12a", "1234567890"} {
		if query, _ := buildOrderListQuery(t, "", search); strings.Contains(query, "LIKE") {
			t.Fatalf("search %q must not match by short number, got %q", search, query)
		}
	}
}

func TestOrderListStatusFilterIgnoresAnEmptyFilter(t *testing.T) {
	query, args := buildOrderListQuery(t, " , ", "")
	if strings.Contains(query, "o.status") || len(args) != 0 {
		t.Fatalf("an empty filter must not restrict status, got %q %v", query, args)
	}
}
