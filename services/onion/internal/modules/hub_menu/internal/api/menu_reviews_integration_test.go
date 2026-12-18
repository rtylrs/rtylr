package api

import (
	"context"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/voxire/onion/internal/modules/hub_menu/internal/application"
	"github.com/voxire/onion/internal/modules/hub_menu/internal/domain"
	"github.com/voxire/onion/internal/modules/hub_menu/internal/infrastructure"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/testutil"
	hubmenuv1 "github.com/voxire/voxie/gen/go/hub/menu/v1"
)

func menuAdminCtx(businessID, userID int64) context.Context {
	return authPkg.WithAuthUser(context.Background(), &authPkg.AuthUser{
		BusinessID: businessID,
		UserID:     userID,
		EffectiveAccess: &authorization.EffectiveAccess{
			BusinessID: businessID,
			IsAdmin:    true,
			Apps: []authorization.EffectiveAppAccess{{
				AppID:       authorization.AppMenu,
				Licensed:    true,
				HasAccess:   true,
				Permissions: []string{"menu:branding:edit", "menu:menus:view"},
			}},
		},
	})
}

func strPtr(v string) *string { return &v }
func i64Ptr(v int64) *int64   { return &v }

func TestMenuReviewsMigrationExists(t *testing.T) {
	// hub/hub_menu_builder.sql was already recorded in schema_migrations on
	// production before hub_menu_reviews was appended to it, so existing
	// databases only get the table through a standalone migration_*.sql file.
	matches, err := filepath.Glob(filepath.Join("..", "..", "sql", "migration_*.sql"))
	if err != nil {
		t.Fatalf("glob migrations: %v", err)
	}
	found := false
	for _, path := range matches {
		raw, readErr := os.ReadFile(path)
		if readErr != nil {
			t.Fatalf("read %s: %v", path, readErr)
		}
		if strings.Contains(string(raw), "CREATE TABLE IF NOT EXISTS `hub_menu_reviews`") ||
			strings.Contains(string(raw), "CREATE TABLE IF NOT EXISTS hub_menu_reviews") {
			found = true
			break
		}
	}
	if !found {
		t.Fatal("no standalone migration_*.sql creates hub_menu_reviews for existing databases")
	}
}

func TestMenuReviews_EmptyFiltersIsolationAndPublicEndpoints(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()

	const (
		bizA  int64 = 994101
		userA int64 = 994102
		bizB  int64 = 994103
		userB int64 = 994104
		loc1  int64 = 4101
		loc2  int64 = 4102
	)
	testutil.GrantBusinessAccess(t, db, bizA, userA)
	testutil.GrantBusinessAccess(t, db, bizB, userB)

	cleanup := func() {
		_, _ = db.ExecContext(ctx, `DELETE FROM hub_menu_reviews WHERE business_id IN (?, ?)`, bizA, bizB)
		_, _ = db.ExecContext(ctx, `DELETE FROM hub_menu_profiles WHERE business_id IN (?, ?)`, bizA, bizB)
	}
	cleanup()
	t.Cleanup(cleanup)

	repo := infrastructure.NewRepository(db)
	svc := application.NewService(ctx, repo)
	api := NewMenuAPI(svc)

	ctxA := menuAdminCtx(bizA, userA)
	ctxB := menuAdminCtx(bizB, userB)

	// 1. Business with zero reviews returns 200 with an empty list.
	emptyResp, err := api.ListMenuReviews(ctxA, &hubmenuv1.ListMenuReviewsRequest{})
	if err != nil {
		t.Fatalf("ListMenuReviews empty: %v", err)
	}
	if len(emptyResp.GetReviews()) != 0 {
		t.Fatalf("empty business reviews = %d, want 0", len(emptyResp.GetReviews()))
	}

	// Publish menu profiles with pages.reviews enabled so public submission works.
	for _, biz := range []int64{bizA, bizB} {
		if _, err := svc.SaveMenuProfileDraft(ctx, biz, domain.SaveMenuProfileDraftInput{
			LocationID:      0,
			DraftConfigJSON: `{"pages":{"reviews":true}}`,
		}); err != nil {
			t.Fatalf("SaveMenuProfileDraft biz %d: %v", biz, err)
		}
		if _, err := svc.PublishMenuProfile(ctx, biz, 0); err != nil {
			t.Fatalf("PublishMenuProfile biz %d: %v", biz, err)
		}
	}

	// 2. Public review submissions for two locations in bizA and one in bizB.
	r1, err := api.CreatePublicMenuReview(ctx, &hubmenuv1.CreatePublicMenuReviewRequest{
		BusinessId: bizA, LocationId: i64Ptr(loc1), AuthorName: strPtr("Alice"), Rating: 5, Comment: "Great espresso",
	})
	if err != nil {
		t.Fatalf("CreatePublicMenuReview r1: %v", err)
	}
	r2, err := api.CreatePublicMenuReview(ctx, &hubmenuv1.CreatePublicMenuReviewRequest{
		BusinessId: bizA, LocationId: i64Ptr(loc2), AuthorName: strPtr("Bob"), Rating: 4, Comment: "Nice latte",
	})
	if err != nil {
		t.Fatalf("CreatePublicMenuReview r2: %v", err)
	}
	r3, err := api.CreatePublicMenuReview(ctx, &hubmenuv1.CreatePublicMenuReviewRequest{
		BusinessId: bizA, LocationId: i64Ptr(loc1), AuthorName: strPtr("Cara"), Rating: 2, Comment: "Slow queue",
	})
	if err != nil {
		t.Fatalf("CreatePublicMenuReview r3: %v", err)
	}
	if _, err := api.CreatePublicMenuReview(ctx, &hubmenuv1.CreatePublicMenuReviewRequest{
		BusinessId: bizB, LocationId: i64Ptr(loc1), AuthorName: strPtr("Other Biz Guest"), Rating: 5, Comment: "Private to B",
	}); err != nil {
		t.Fatalf("CreatePublicMenuReview bizB: %v", err)
	}

	// Approve r1, hide r3, leave r2 pending.
	if _, err := api.UpdateMenuReviewStatus(ctxA, &hubmenuv1.UpdateMenuReviewStatusRequest{
		Id: r1.GetReview().GetId(), Status: "approved",
	}); err != nil {
		t.Fatalf("approve r1: %v", err)
	}
	if _, err := api.UpdateMenuReviewStatus(ctxA, &hubmenuv1.UpdateMenuReviewStatusRequest{
		Id: r3.GetReview().GetId(), Status: "hidden",
	}); err != nil {
		t.Fatalf("hide r3: %v", err)
	}

	// 3. Unfiltered list for bizA returns only bizA's 3 reviews (never bizB's).
	allA, err := api.ListMenuReviews(ctxA, &hubmenuv1.ListMenuReviewsRequest{})
	if err != nil {
		t.Fatalf("ListMenuReviews all bizA: %v", err)
	}
	if len(allA.GetReviews()) != 3 {
		t.Fatalf("bizA reviews = %d, want 3", len(allA.GetReviews()))
	}
	for _, r := range allA.GetReviews() {
		if r.GetAuthorName() == "Other Biz Guest" {
			t.Fatal("bizA saw bizB's review")
		}
	}

	// 4. Filter by location.
	byLoc1, err := api.ListMenuReviews(ctxA, &hubmenuv1.ListMenuReviewsRequest{LocationId: i64Ptr(loc1)})
	if err != nil {
		t.Fatalf("ListMenuReviews loc1: %v", err)
	}
	if len(byLoc1.GetReviews()) != 2 {
		t.Fatalf("loc1 reviews = %d, want 2", len(byLoc1.GetReviews()))
	}
	byLoc2, err := api.ListMenuReviews(ctxA, &hubmenuv1.ListMenuReviewsRequest{LocationId: i64Ptr(loc2)})
	if err != nil {
		t.Fatalf("ListMenuReviews loc2: %v", err)
	}
	if len(byLoc2.GetReviews()) != 1 || byLoc2.GetReviews()[0].GetId() != r2.GetReview().GetId() {
		t.Fatalf("loc2 reviews = %+v, want only r2", byLoc2.GetReviews())
	}

	// 5. Filter by status.
	byApproved, err := api.ListMenuReviews(ctxA, &hubmenuv1.ListMenuReviewsRequest{Status: strPtr("approved")})
	if err != nil {
		t.Fatalf("ListMenuReviews approved: %v", err)
	}
	if len(byApproved.GetReviews()) != 1 || byApproved.GetReviews()[0].GetId() != r1.GetReview().GetId() {
		t.Fatalf("approved reviews = %+v, want only r1", byApproved.GetReviews())
	}

	// 6. Business B sees only its own 1 review.
	allB, err := api.ListMenuReviews(ctxB, &hubmenuv1.ListMenuReviewsRequest{})
	if err != nil {
		t.Fatalf("ListMenuReviews bizB: %v", err)
	}
	if len(allB.GetReviews()) != 1 || allB.GetReviews()[0].GetAuthorName() != "Other Biz Guest" {
		t.Fatalf("bizB reviews = %+v, want only Other Biz Guest", allB.GetReviews())
	}

	// 7. Public approved list returns only approved reviews for bizA at loc1.
	pubApproved, err := repo.ListApprovedPublicMenuReviews(ctx, bizA, loc1)
	if err != nil {
		t.Fatalf("ListApprovedPublicMenuReviews: %v", err)
	}
	if len(pubApproved) != 1 || pubApproved[0].ID != r1.GetReview().GetId() {
		t.Fatalf("public approved reviews = %+v, want only r1", pubApproved)
	}
}
