package application

import (
	"context"
	"errors"
	"reflect"
	"slices"
	"testing"

	"github.com/voxire/onion/internal/modules/hub_menu/internal/domain"
)

type storedPrep struct {
	businessID int64
	row        domain.BranchPrepMinutes
}

// prepRepo mirrors the ListBranchItemPrepMinutes query filters.
type prepRepo struct {
	repository
	rows  []storedPrep
	saved []domain.BranchMenuItem
}

func (r *prepRepo) ListBranchItemPrepMinutes(_ context.Context, businessID, locationID int64, ids []int64) ([]domain.BranchPrepMinutes, error) {
	var out []domain.BranchPrepMinutes
	for _, s := range r.rows {
		if s.businessID != businessID || (s.row.LocationID != locationID && s.row.LocationID != 0) {
			continue
		}
		if slices.Contains(ids, s.row.MenuItemID) {
			out = append(out, s.row)
		}
	}
	return out, nil
}

func (r *prepRepo) UpsertBranchMenuItem(_ context.Context, item domain.BranchMenuItem) error {
	r.saved = append(r.saved, item)
	return nil
}

func (r *prepRepo) ListBranchMenuItems(_ context.Context, _, _ int64) ([]domain.BranchMenuItem, error) {
	return r.saved, nil
}

func prep(businessID, locationID, itemID int64, minutes int32) storedPrep {
	return storedPrep{businessID, domain.BranchPrepMinutes{LocationID: locationID, MenuItemID: itemID, PrepMinutes: minutes}}
}

func TestPrepMinutesResolvesBranchThenDefault(t *testing.T) {
	const biz, branch = int64(7), int64(3)
	repo := &prepRepo{rows: []storedPrep{
		prep(biz, branch, 10, 4), // branch overrides the default below
		prep(biz, 0, 10, 12),
		prep(biz, 0, 11, 0), // default only; zero is a real value
		prep(biz, 9, 12, 5), // another branch's value does not apply
		prep(8, 0, 13, 6),   // another business's default for an item asked about
		prep(8, branch, 10, 30),
	}}
	svc := NewService(context.Background(), repo)

	got, err := svc.PrepMinutes(context.Background(), biz, branch, []int64{10, 11, 12, 13, 14, 10})
	if err != nil {
		t.Fatalf("PrepMinutes: %v", err)
	}
	want := map[int64]int{10: 4, 11: 0}
	if !reflect.DeepEqual(got, want) {
		t.Fatalf("got %v, want %v", got, want)
	}

	got, err = svc.PrepMinutes(context.Background(), biz, 0, []int64{10, 11})
	if err != nil {
		t.Fatalf("PrepMinutes at location 0: %v", err)
	}
	if want := map[int64]int{10: 12, 11: 0}; !reflect.DeepEqual(got, want) {
		t.Fatalf("location 0: got %v, want %v", got, want)
	}
}

func TestPrepMinutesEmptyInputs(t *testing.T) {
	svc := NewService(context.Background(), &prepRepo{rows: []storedPrep{prep(7, 0, 10, 4)}})
	for _, ids := range [][]int64{nil, {0, -1}} {
		got, err := svc.PrepMinutes(context.Background(), 7, 0, ids)
		if err != nil || got == nil || len(got) != 0 {
			t.Fatalf("ids %v: got %v, %v; want empty map", ids, got, err)
		}
	}
}

func TestUpsertBranchMenuItemValidatesPrepMinutes(t *testing.T) {
	minutes := func(v int32) *int32 { return &v }
	for _, tc := range []struct {
		name    string
		value   *int32
		wantErr bool
	}{
		{"unset", nil, false},
		{"zero", minutes(0), false},
		{"max", minutes(domain.MaxPrepMinutes), false},
		{"negative", minutes(-1), true},
		{"over max", minutes(domain.MaxPrepMinutes + 1), true},
	} {
		t.Run(tc.name, func(t *testing.T) {
			repo := &prepRepo{}
			svc := NewService(context.Background(), repo)
			_, err := svc.UpsertBranchMenuItem(context.Background(), 7, domain.BranchMenuItem{MenuItemID: 10, PrepMinutes: tc.value})
			if tc.wantErr {
				if !errors.Is(err, domain.ErrBranchItemInvalidInput) || len(repo.saved) != 0 {
					t.Fatalf("want invalid input and nothing saved, got %v (saved %d)", err, len(repo.saved))
				}
				return
			}
			if err != nil {
				t.Fatalf("unexpected error: %v", err)
			}
			if !reflect.DeepEqual(repo.saved[0].PrepMinutes, tc.value) {
				t.Fatalf("saved %v, want %v", repo.saved[0].PrepMinutes, tc.value)
			}
		})
	}
}
