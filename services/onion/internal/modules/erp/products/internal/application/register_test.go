package application

import (
	"context"
	"math"
	"testing"

	"github.com/voxire/onion/internal/modules/erp/products/internal/domain"
)

// registerPageRepo records the page ListForRegister asks the repository for.
type registerPageRepo struct {
	repository
	query         string
	limit, offset int
}

func (r *registerPageRepo) ListRegisterProducts(_ context.Context, _ int64, query string, limit, offset int) ([]domain.RegisterProductPick, bool, error) {
	r.query, r.limit, r.offset = query, limit, offset
	return nil, false, nil
}

func TestListForRegisterPages(t *testing.T) {
	cases := []struct {
		name               string
		page, pageSize     int64
		wantLimit, wantOff int
	}{
		{name: "defaults", wantLimit: registerProductPageSize},
		{name: "over the cap", page: 1, pageSize: 1000, wantLimit: registerProductPageSize},
		{name: "third page of 20", page: 3, pageSize: 20, wantLimit: 20, wantOff: 40},
		{name: "page past int32", page: 30_000_000, pageSize: 100, wantLimit: 100, wantOff: (math.MaxInt32/100 - 1) * 100},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			repo := &registerPageRepo{}
			if _, _, err := NewService(repo).ListForRegister(context.Background(), 1, "  cups ", tc.page, tc.pageSize); err != nil {
				t.Fatal(err)
			}
			if repo.limit != tc.wantLimit || repo.offset != tc.wantOff || repo.query != "cups" {
				t.Fatalf("query %q limit %d offset %d, want cups, %d and %d", repo.query, repo.limit, repo.offset, tc.wantLimit, tc.wantOff)
			}
		})
	}
}
