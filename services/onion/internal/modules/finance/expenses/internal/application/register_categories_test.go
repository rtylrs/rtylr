package application

import (
	"context"
	"math"
	"testing"
)

func TestListCategoriesForRegisterCapsThePage(t *testing.T) {
	cases := []struct {
		name                  string
		page, pageSize        int64
		wantLimit, wantOffset int
	}{
		{name: "defaults", wantLimit: 200, wantOffset: 0},
		{name: "too large", page: 1, pageSize: 1000, wantLimit: 200, wantOffset: 0},
		{name: "second page of 50", page: 2, pageSize: 50, wantLimit: 50, wantOffset: 50},
		{name: "page past int32", page: 30_000_000, pageSize: 200, wantLimit: 200, wantOffset: (math.MaxInt32/200 - 1) * 200},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			repo := &mockRepo{}
			s := &Service{repo: repo}
			if _, _, err := s.ListCategoriesForRegister(context.Background(), 1, tc.page, tc.pageSize); err != nil {
				t.Fatal(err)
			}
			if repo.pickLimit != tc.wantLimit || repo.pickOffset != tc.wantOffset {
				t.Fatalf("limit %d offset %d, want %d %d", repo.pickLimit, repo.pickOffset, tc.wantLimit, tc.wantOffset)
			}
		})
	}
}
