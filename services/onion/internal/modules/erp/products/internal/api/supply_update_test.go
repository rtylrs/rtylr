package api

import (
	"net/http/httptest"
	"strings"
	"testing"

	"github.com/voxire/onion/internal/modules/erp/products/internal/domain"
	erpproductv1 "github.com/voxire/voxie/gen/go/erp/product/v1"
)

// TestProductUpdateCarriesAnExplicitSupplyFalse checks the Operations form can
// turn the supply flag off: false in the JSON body is a present field.
func TestProductUpdateCarriesAnExplicitSupplyFalse(t *testing.T) {
	req := httptest.NewRequest("PUT", "/erp/product/v1/products/1", strings.NewReader(`{"name":"Cups","is_supply":false}`))
	req.Header.Set("Content-Type", "application/json")
	body, present, err := decodeProductUpdateBody(httptest.NewRecorder(), req)
	if err != nil {
		t.Fatalf("decodeProductUpdateBody: %v", err)
	}
	input := productUpdateInput(body, present)
	if !input.PresentFields[domain.ProductFieldIsSupply] || input.IsSupply {
		t.Fatalf("is_supply present %v, value %v; want present and false", input.PresentFields[domain.ProductFieldIsSupply], input.IsSupply)
	}
}

// TestProductUpdateWithoutSupplyLeavesItOut checks a body that never mentions
// is_supply does not mark it, so the current value is kept.
func TestProductUpdateWithoutSupplyLeavesItOut(t *testing.T) {
	if input := productUpdateInput(&erpproductv1.UpdateProductBody{Name: "Cups"}, nil); input.PresentFields[domain.ProductFieldIsSupply] {
		t.Fatal("an update without is_supply marked it present")
	}
	off := false
	if input := productUpdateInput(&erpproductv1.UpdateProductBody{Name: "Cups", IsSupply: &off}, nil); !input.PresentFields[domain.ProductFieldIsSupply] {
		t.Fatal("a generated client sending is_supply false did not mark it present")
	}
}
