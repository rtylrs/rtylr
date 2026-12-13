package application

import (
	"context"
	"math"
	"testing"

	"github.com/voxire/onion/internal/modules/pos/users/internal/domain"
)

// staffPageRepo records the page ListStaffForRegister asks the repository for.
type staffPageRepo struct {
	repository
	limit, offset int
}

func (r *staffPageRepo) ListStaffPicks(_ context.Context, _, _ int64, limit, offset int) ([]domain.StaffPick, bool, error) {
	r.limit, r.offset = limit, offset
	return nil, false, nil
}

func TestListStaffForRegisterPages(t *testing.T) {
	cases := []struct {
		name               string
		page, pageSize     int64
		wantLimit, wantOff int
	}{
		{name: "defaults", page: 0, pageSize: 0, wantLimit: registerStaffPageSize, wantOff: 0},
		{name: "over the cap", page: 1, pageSize: 1000, wantLimit: registerStaffPageSize, wantOff: 0},
		{name: "second page of 50", page: 2, pageSize: 50, wantLimit: 50, wantOff: 50},
		{name: "page past int32", page: 30_000_000, pageSize: 200, wantLimit: 200, wantOff: (math.MaxInt32/200 - 1) * 200},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			repo := &staffPageRepo{}
			s := &Service{repo: repo}
			if _, _, err := s.ListStaffForRegister(context.Background(), 1, 1, tc.page, tc.pageSize); err != nil {
				t.Fatal(err)
			}
			if repo.limit != tc.wantLimit || repo.offset != tc.wantOff {
				t.Fatalf("limit %d offset %d, want %d and %d", repo.limit, repo.offset, tc.wantLimit, tc.wantOff)
			}
		})
	}
}
