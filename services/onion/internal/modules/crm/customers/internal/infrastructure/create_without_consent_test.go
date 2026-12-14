package infrastructure_test

import (
	"context"
	"testing"

	"github.com/voxire/onion/internal/modules/crm/customers/internal/domain"
	"github.com/voxire/onion/internal/modules/crm/customers/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

// TestCreateCustomer_WithoutConsent checks that a customer added with no
// consent record, as the POS customer lookup adds one, is stored with no
// consent instead of failing on the JSON column, and that updating it with
// none keeps it that way.
func TestCreateCustomer_WithoutConsent(t *testing.T) {
	db := testutil.OpenDBLikeAPI(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()

	id, err := repo.CreateCustomer(ctx, domain.CustomerInput{OwnerID: testutil.OwnerID, BusinessID: testutil.BusinessID, FirstName: "Walk-in", Phone: "+961-71-000009"})
	if err != nil {
		t.Fatalf("CreateCustomer without consent: %v", err)
	}
	consent := func() []byte {
		t.Helper()
		var c []byte
		if err := db.QueryRowContext(ctx, "SELECT consent FROM crm_customers WHERE id = ? AND business_id = ?", id, testutil.BusinessID).Scan(&c); err != nil {
			t.Fatal(err)
		}
		return c
	}
	if c := consent(); c != nil {
		t.Fatalf("consent = %q, want SQL NULL: no record is not consent", c)
	}

	if err := repo.UpdateCustomer(ctx, domain.CustomerUpdateInput{ID: id, BusinessID: testutil.BusinessID, FirstName: "Walk-in", LastName: "Guest"}); err != nil {
		t.Fatalf("UpdateCustomer without consent: %v", err)
	}
	if c := consent(); c != nil {
		t.Fatalf("consent after update = %q, want SQL NULL", c)
	}

	given := []byte(`{"sms":true}`)
	if _, err := repo.CreateCustomer(ctx, domain.CustomerInput{OwnerID: testutil.OwnerID, BusinessID: testutil.BusinessID, FirstName: "Opted in", Consent: given}); err != nil {
		t.Fatalf("CreateCustomer with consent: %v", err)
	}
}
