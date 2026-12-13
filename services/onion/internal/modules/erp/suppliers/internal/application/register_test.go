package application

import (
	"context"
	"math"
	"testing"

	"github.com/voxire/onion/internal/modules/erp/suppliers/internal/domain"
)

func TestFindOrCreateForRegisterReturnsTheExistingSupplier(t *testing.T) {
	repo := &mockRepo{existing: &domain.SupplierPick{ID: 4, Name: "Dairy Co", Phone: "01 234"}}
	s := &Service{repo: repo}

	got, created, err := s.FindOrCreateForRegister(context.Background(), 1, "  dairy co ", "")
	if err != nil {
		t.Fatal(err)
	}
	if created || got.ID != 4 {
		t.Fatalf("got %+v created=%v, want supplier 4 not created", got, created)
	}
	if len(repo.created) != 0 {
		t.Fatalf("a second supplier was added: %+v", repo.created)
	}
}

func TestFindOrCreateForRegisterAddsAnActiveSupplierByName(t *testing.T) {
	repo := &mockRepo{createID: 12}
	s := &Service{repo: repo}

	got, created, err := s.FindOrCreateForRegister(context.Background(), 1, " Milk Van ", " 70 111 ")
	if err != nil {
		t.Fatal(err)
	}
	if !created || got.ID != 12 || got.Name != "Milk Van" || got.Phone != "70 111" {
		t.Fatalf("got %+v created=%v", got, created)
	}
	if len(repo.created) != 1 || !repo.created[0].IsActive || repo.created[0].Name != "Milk Van" {
		t.Fatalf("stored %+v, want one active supplier named Milk Van", repo.created)
	}
}

func TestFindOrCreateForRegisterRefusesABlankName(t *testing.T) {
	repo := &mockRepo{createID: 12}
	s := &Service{repo: repo}

	if _, _, err := s.FindOrCreateForRegister(context.Background(), 1, "   ", ""); err == nil {
		t.Fatal("a blank name was accepted")
	}
	if len(repo.created) != 0 {
		t.Fatalf("stored %+v", repo.created)
	}
}

func TestSearchForRegisterCapsThePage(t *testing.T) {
	cases := []struct {
		name               string
		page, pageSize     int64
		wantLimit, wantOff int
	}{
		{name: "defaults", page: 0, pageSize: 0, wantLimit: 100, wantOff: 0},
		{name: "too large", page: 1, pageSize: 5000, wantLimit: 100, wantOff: 0},
		{name: "third page of 20", page: 3, pageSize: 20, wantLimit: 20, wantOff: 40},
		{name: "page past int32", page: 30_000_000, pageSize: 100, wantLimit: 100, wantOff: (math.MaxInt32/100 - 1) * 100},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			repo := &mockRepo{}
			s := &Service{repo: repo}
			if _, _, err := s.SearchForRegister(context.Background(), 1, " milk ", tc.page, tc.pageSize); err != nil {
				t.Fatal(err)
			}
			if repo.searchLimit != tc.wantLimit || repo.searchSkip != tc.wantOff || repo.searchQuery != "milk" {
				t.Fatalf("searched %q limit %d offset %d", repo.searchQuery, repo.searchLimit, repo.searchSkip)
			}
		})
	}
}
