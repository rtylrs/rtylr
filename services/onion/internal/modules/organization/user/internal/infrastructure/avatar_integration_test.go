package infrastructure_test

import (
	"context"
	"testing"

	"github.com/voxire/onion/internal/modules/organization/user/internal/domain"
	"github.com/voxire/onion/internal/modules/organization/user/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

func TestUser_AvatarRoundTripAndBusinessList(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()
	t.Cleanup(func() { _ = repo.SetUserAvatar(ctx, testutil.OwnerID, nil) })

	if got, err := repo.GetUserAvatar(ctx, testutil.OwnerID); err != nil || got != nil {
		t.Fatalf("default avatar = %+v, %v; want none", got, err)
	}

	two := int32(2)
	stored := domain.Avatar{Kind: "emoji", Emoji: "🗿", Color: &two}
	if err := repo.SetUserAvatar(ctx, testutil.OwnerID, &stored); err != nil {
		t.Fatalf("SetUserAvatar: %v", err)
	}
	if got, err := repo.GetUserAvatar(ctx, testutil.OwnerID); err != nil || got == nil || got.Emoji != "🗿" || got.Color == nil || *got.Color != 2 {
		t.Fatalf("stored avatar = %+v, %v; want %+v", got, err, stored)
	}

	avatars, err := repo.ListBusinessUserAvatars(ctx, testutil.BusinessID)
	if err != nil {
		t.Fatalf("ListBusinessUserAvatars: %v", err)
	}
	if got, ok := avatars[testutil.OwnerID]; !ok || got.Kind != stored.Kind || got.Emoji != stored.Emoji || got.URL != "" || got.Color == nil || *got.Color != *stored.Color {
		t.Fatalf("business list = %v; want the owner's avatar", avatars)
	}

	// Another business does not see this owner.
	other, err := repo.ListBusinessUserAvatars(ctx, testutil.BusinessID+999999)
	if err != nil {
		t.Fatalf("ListBusinessUserAvatars other business: %v", err)
	}
	if _, leaked := other[testutil.OwnerID]; leaked {
		t.Fatal("an unrelated business listed the owner's avatar")
	}

	if err := repo.SetUserAvatar(ctx, testutil.OwnerID, nil); err != nil {
		t.Fatalf("reset: %v", err)
	}
	if got, _ := repo.GetUserAvatar(ctx, testutil.OwnerID); got != nil {
		t.Fatalf("after reset = %+v; want none", got)
	}
}
