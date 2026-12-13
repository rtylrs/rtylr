package infrastructure_test

import (
	"context"
	"database/sql"
	"encoding/json"
	"errors"
	"fmt"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/erp/products"
	"github.com/voxire/onion/internal/modules/erp/products/internal/domain"
	"github.com/voxire/onion/internal/modules/erp/products/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/auth"
	"github.com/voxire/onion/internal/platform/authorization"
	"github.com/voxire/onion/internal/testutil"
	posmenuitemv1 "github.com/voxire/voxie/gen/go/pos/menu_item/v1"
)

func seedRegisterProduct(t *testing.T, repo *infrastructure.Repository, businessID int64, input domain.ProductInput) int64 {
	t.Helper()
	id, err := repo.CreateProduct(context.Background(), businessID, input)
	if err != nil {
		t.Fatalf("seed %q: %v", input.Name, err)
	}
	t.Cleanup(func() {
		if err := repo.DeleteProduct(context.Background(), businessID, id); err != nil {
			t.Errorf("clean up %q: %v", input.Name, err)
		}
	})
	return id
}

// TestRegisterProductListPutsSuppliesFirstAndStaysInItsBusiness seeds the same
// names in two businesses plus an inactive product, and checks the Register
// sees only its own active rows, supplies before the rest.
func TestRegisterProductListPutsSuppliesFirstAndStaysInItsBusiness(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()
	tag := fmt.Sprintf("Regprod%d", time.Now().UnixNano())
	product := func(name, sku string, active, supply bool) domain.ProductInput {
		return domain.ProductInput{Name: tag + name, SKU: sku, Unit: "pcs", IsActive: active, IsSupply: supply}
	}

	croissant := seedRegisterProduct(t, repo, testutil.OwnerID, product(" A Croissant", tag+"-CR", true, false))
	cups := seedRegisterProduct(t, repo, testutil.OwnerID, product(" Z Cups", tag+"-CUP", true, true))
	retired := seedRegisterProduct(t, repo, testutil.OwnerID, product(" Old Cups", tag+"-OLD", false, true))
	other := seedRegisterProduct(t, repo, testutil.OtherBusinessID, product(" Z Cups", tag+"-CUP-B", true, true))

	picks, hasMore, err := repo.ListRegisterProducts(ctx, testutil.OwnerID, tag, 50, 0)
	if err != nil {
		t.Fatal(err)
	}
	ids := make([]int64, 0, len(picks))
	for _, p := range picks {
		ids = append(ids, p.ID)
	}
	testutil.AssertTenantIsolation(t, ids, []int64{cups, croissant}, []int64{other, retired})
	if len(picks) != 2 || picks[0].ID != cups || !picks[0].IsSupply || picks[1].ID != croissant || picks[1].IsSupply || hasMore {
		t.Fatalf("picks %+v, has_more %v; want the supply first, then the croissant", picks, hasMore)
	}
	if picks[0].SKU != tag+"-CUP" || picks[0].Unit != "pcs" {
		t.Fatalf("supply pick %+v, want its SKU and unit", picks[0])
	}

	bySKU, _, err := repo.ListRegisterProducts(ctx, testutil.OwnerID, tag+"-CR", 50, 0)
	if err != nil || len(bySKU) != 1 || bySKU[0].ID != croissant {
		t.Fatalf("SKU search returned %+v, %v; want only the croissant", bySKU, err)
	}

	page, more, err := repo.ListRegisterProducts(ctx, testutil.OwnerID, tag, 1, 0)
	if err != nil || len(page) != 1 || page[0].ID != cups || !more {
		t.Fatalf("first page of one: %+v, has_more %v, %v", page, more, err)
	}
}

// TestRegisterProductSearchTreatsWildcardsLiterally checks a typed % or _
// matches itself and not any character.
func TestRegisterProductSearchTreatsWildcardsLiterally(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()
	tag := fmt.Sprintf("Regpwild%d", time.Now().UnixNano())
	ids := map[string]int64{}
	for i, name := range []string{" 1_2", " 1x2", " 100% Juice", " 1000 Juice"} {
		ids[name] = seedRegisterProduct(t, repo, testutil.OwnerID, domain.ProductInput{Name: tag + name, SKU: fmt.Sprintf("%s-%d", tag, i), IsActive: true})
	}
	for query, want := range map[string]string{tag + " 1_2": " 1_2", tag + " 100%": " 100% Juice"} {
		picks, _, err := repo.ListRegisterProducts(ctx, testutil.OwnerID, query, 50, 0)
		if err != nil {
			t.Fatal(err)
		}
		if len(picks) != 1 || picks[0].ID != ids[want] {
			t.Errorf("query %q returned %+v, want only %q", query, picks, tag+want)
		}
	}
}

// TestSupplyFlagSurvivesUpdatesThatDoNotCarryIt checks an update that leaves
// is_supply out keeps it, including the older full-input callers, and one that
// carries it changes it.
func TestSupplyFlagSurvivesUpdatesThatDoNotCarryIt(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()
	input := domain.ProductInput{Name: fmt.Sprintf("Supply flag %d", time.Now().UnixNano()), IsActive: true, IsSupply: true}
	id := seedRegisterProduct(t, repo, testutil.OwnerID, input)
	read := func() bool {
		t.Helper()
		p, err := repo.GetProduct(ctx, testutil.OwnerID, id)
		if err != nil {
			t.Fatal(err)
		}
		return p.IsSupply
	}
	if !read() {
		t.Fatal("a product created as a supply did not store the flag")
	}

	legacy := input
	legacy.IsSupply = false
	legacy.Description = "full-input update that never heard of supplies"
	if err := repo.UpdateProduct(ctx, testutil.OwnerID, id, legacy); err != nil {
		t.Fatal(err)
	}
	if !read() {
		t.Fatal("a full-input update without the field cleared the supply flag")
	}

	partial := domain.ProductInput{Name: "renamed", PresentFields: map[string]bool{domain.ProductFieldName: true}}
	if err := repo.UpdateProduct(ctx, testutil.OwnerID, id, partial); err != nil {
		t.Fatal(err)
	}
	if !read() {
		t.Fatal("a partial update without the field cleared the supply flag")
	}

	clear := domain.ProductInput{IsSupply: false, PresentFields: map[string]bool{domain.ProductFieldIsSupply: true}}
	if err := repo.UpdateProduct(ctx, testutil.OwnerID, id, clear); err != nil {
		t.Fatal(err)
	}
	if read() {
		t.Fatal("an update carrying is_supply false did not clear it")
	}
}

// TestPOSMenuLeavesSuppliesOut checks the selling menu the POS reads lists a
// product until it is marked a supply.
func TestPOSMenuLeavesSuppliesOut(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()
	stamp := time.Now().UnixNano()
	input := domain.ProductInput{Name: fmt.Sprintf("Menu supply %d", stamp), SKU: fmt.Sprintf("MENU-%d", stamp), SalePrice: 2, IsActive: true}
	id := seedRegisterProduct(t, repo, testutil.BusinessID, input)

	mux := http.NewServeMux()
	products.NewModule(ctx, db).RegisterAPI(mux)
	user := &auth.AuthUser{
		UserID: 1002, BusinessID: testutil.BusinessID,
		EffectiveAccess: &authorization.EffectiveAccess{Apps: []authorization.EffectiveAppAccess{{
			AppID: authorization.AppPOS, Licensed: true, HasAccess: true,
			Permissions:      []string{"pos:orders:create"},
			PermissionScopes: map[string][]authorization.Scope{"pos:orders:create": {{Type: "pos_location", ID: "3001"}}},
		}}},
	}
	onMenu := func() bool {
		t.Helper()
		request := httptest.NewRequest(http.MethodGet, "/pos/menu-item/v1/catalog", nil).WithContext(auth.WithAuthUser(ctx, user))
		response := httptest.NewRecorder()
		mux.ServeHTTP(response, request)
		if response.Code != http.StatusOK {
			t.Fatalf("catalog status %d", response.Code)
		}
		var payload posmenuitemv1.ListMenuItemsResponse
		if err := json.Unmarshal(response.Body.Bytes(), &payload); err != nil {
			t.Fatal(err)
		}
		for _, item := range payload.Items {
			if item.GetId() == id {
				return true
			}
		}
		return false
	}
	if !onMenu() {
		t.Fatal("a product that is not a supply is missing from the menu")
	}
	// Mark and unmark through Operations' own update endpoint, so the
	// service (and its cache clearing) runs, not just the repository.
	owner := &auth.AuthUser{
		UserID: testutil.BusinessID, BusinessID: testutil.BusinessID,
		EffectiveAccess: &authorization.EffectiveAccess{
			BusinessID: testutil.BusinessID, IsOwner: true, AuthorizationVersion: 1,
			Apps: []authorization.EffectiveAppAccess{{
				AppID: authorization.AppERP, Licensed: true, HasAccess: true,
				Permissions: []string{"erp:products:edit", "erp:products:view"},
			}},
		},
	}
	setSupply := func(on bool) {
		t.Helper()
		body := fmt.Sprintf(`{"name":%q,"sku":%q,"is_supply":%t}`, input.Name, input.SKU, on)
		request := httptest.NewRequest(http.MethodPut, fmt.Sprintf("/erp/product/v1/products/%d", id), strings.NewReader(body)).
			WithContext(auth.WithAuthUser(ctx, owner))
		request.Header.Set("Content-Type", "application/json")
		response := httptest.NewRecorder()
		mux.ServeHTTP(response, request)
		if response.Code != http.StatusOK {
			t.Fatalf("update status %d: %s", response.Code, response.Body.String())
		}
	}
	setSupply(true)
	if onMenu() {
		t.Fatal("a supply is still on the POS selling menu")
	}
	setSupply(false)
	if !onMenu() {
		t.Fatal("an unmarked supply did not come back on the POS selling menu")
	}
}

// TestSalesProductRefusesSupplies checks that the price lookup behind public
// online ordering and the store checkout treats a supply as missing, and that
// another business's product of the same name still prices.
func TestSalesProductRefusesSupplies(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()
	const otherBusinessID int64 = 9200191
	stamp := time.Now().UnixNano()
	cups := seedRegisterProduct(t, repo, testutil.BusinessID, domain.ProductInput{Name: "Paper cups", SKU: fmt.Sprintf("SALE-A-%d", stamp), SalePrice: 3, IsActive: true})
	otherCups := seedRegisterProduct(t, repo, otherBusinessID, domain.ProductInput{Name: "Paper cups", SKU: fmt.Sprintf("SALE-B-%d", stamp), SalePrice: 3, IsActive: true})

	if _, _, _, _, err := repo.SalesProduct(ctx, testutil.BusinessID, cups); err != nil {
		t.Fatalf("a product for sale must price: %v", err)
	}
	if _, err := db.ExecContext(ctx, "UPDATE erp_products SET is_supply = TRUE WHERE id = ?", cups); err != nil {
		t.Fatal(err)
	}
	if _, _, _, _, err := repo.SalesProduct(ctx, testutil.BusinessID, cups); !errors.Is(err, sql.ErrNoRows) {
		t.Fatalf("a supply priced for sale: error = %v, want sql.ErrNoRows", err)
	}
	if _, _, _, _, err := repo.SalesProduct(ctx, otherBusinessID, otherCups); err != nil {
		t.Fatalf("the other business's product must still price: %v", err)
	}
}
