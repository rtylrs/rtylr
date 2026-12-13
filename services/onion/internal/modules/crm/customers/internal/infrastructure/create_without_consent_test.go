package infrastructure_test

import (
	"context"
	"database/sql"
	"fmt"
	"os"
	"testing"

	"github.com/voxire/onion/internal/modules/crm/customers/internal/domain"
	"github.com/voxire/onion/internal/modules/crm/customers/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

// openInterpolatedDB connects the way the API does, with interpolateParams,
// which writes an empty JSON value as the literal ” that testutil.OpenDB's
// prepared statements never show.
func openInterpolatedDB(t *testing.T) *sql.DB {
	t.Helper()
	testutil.OpenDB(t) // skips without DB_HOST, like every integration test
	env := func(key, def string) string {
		if v := os.Getenv(key); v != "" {
			return v
		}
		return def
	}
	dsn := fmt.Sprintf("%s:%s@tcp(%s:%s)/%s?parseTime=true&loc=UTC&charset=utf8mb4&interpolateParams=true",
		env("DB_USER", "onion"), env("DB_PASSWORD", "onionpw"), os.Getenv("DB_HOST"), env("DB_PORT", "3306"), env("DB_NAME", "onion_test"))
	db, err := sql.Open("mysql", dsn)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = db.Close() })
	return db
}

// TestCreateCustomer_WithoutConsent checks that a customer added with no
// consent record, as the POS customer lookup adds one, is stored with no
// consent instead of failing on the JSON column, and that updating it with
// none keeps it that way.
func TestCreateCustomer_WithoutConsent(t *testing.T) {
	db := openInterpolatedDB(t)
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
