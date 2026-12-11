package application

import (
	"context"
	"errors"
	"slices"
	"testing"

	"github.com/voxire/onion/internal/platform/authorization"
)

func financeAccess(owner bool, licensed bool, permissions ...string) *authorization.EffectiveAccess {
	return &authorization.EffectiveAccess{
		IsOwner: owner,
		Apps: []authorization.EffectiveAppAccess{{
			AppID: authorization.AppFinance, Licensed: licensed, HasAccess: licensed, Permissions: permissions,
		}},
	}
}

func audienceService(access map[int64]*authorization.EffectiveAccess) *Service {
	s := &Service{}
	s.SetPeople(func(context.Context, int64) ([]Person, error) {
		people := []Person{}
		for _, id := range []int64{1, 2, 3, 4, 5, 6} {
			people = append(people, Person{ID: id})
		}
		return people, nil
	})
	s.SetAccess(func(_ context.Context, _, userID int64) (*authorization.EffectiveAccess, error) {
		if userID == 6 {
			return nil, errors.New("unreadable")
		}
		return access[userID], nil
	})
	return s
}

func TestPeopleAreAddressedByWhatTheyMayDo(t *testing.T) {
	s := audienceService(map[int64]*authorization.EffectiveAccess{
		1: financeAccess(true, true),                              // owner with the app
		2: financeAccess(false, true, "finance:invoices:create"),  // manages invoices
		3: financeAccess(false, true, "finance:invoices:view"),    // only reads them
		4: financeAccess(false, false, "finance:invoices:create"), // lost the licence
		// 5 has no access at all; 6's access cannot be read.
	})
	ctx := context.Background()

	got, err := s.PeopleWithPermission(ctx, 10, authorization.AppFinance, "finance:invoices:create")
	if err != nil {
		t.Fatal(err)
	}
	if !slices.Equal(got, []int64{1, 2}) {
		t.Fatalf("managers = %v, want [1 2]", got)
	}

	got, err = s.KeepWithPermission(ctx, 10, authorization.AppFinance, "", []int64{3, 3, 4, 5, 6, 0, 2})
	if err != nil {
		t.Fatal(err)
	}
	if !slices.Equal(got, []int64{3, 2}) {
		t.Fatalf("with the app = %v, want [3 2]", got)
	}

	if _, err := (&Service{}).KeepWithPermission(ctx, 10, authorization.AppFinance, "", []int64{1}); !errors.Is(err, ErrNotConfigured) {
		t.Fatalf("without an access reader: %v", err)
	}
}
