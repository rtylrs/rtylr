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

func TestOrderListStatusFilterIgnoresAnEmptyFilter(t *testing.T) {
	query, args := buildOrderListQuery(t, " , ", "")
	if strings.Contains(query, "o.status") || len(args) != 0 {
		t.Fatalf("an empty filter must not restrict status, got %q %v", query, args)
	}
}
