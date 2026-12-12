package infrastructure_test

import (
	"context"
	"testing"
	"time"

	"github.com/voxire/onion/internal/testutil"
)

// TestRegisterStaffStaysInItsBusinessAndLocation seeds staff at the same
// location id under two businesses, plus an inactive row and one at another
// location, and checks the Register sees only its own active staff there.
func TestRegisterStaffStaysInItsBusinessAndLocation(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := configuredRepository(db)
	ctx := context.Background()
	base := 880000000 + time.Now().UnixNano()%100000000

	seed := func(businessID, userID, locationID int64, name string, active bool) int64 {
		t.Helper()
		result, err := db.Exec(`INSERT INTO pos_users (owner_id, business_id, user_id, location_id, name, is_active) VALUES (?, ?, ?, ?, ?, ?)`,
			businessID, businessID, userID, locationID, name, active)
		if err != nil {
			t.Fatalf("seed %s: %v", name, err)
		}
		id, err := result.LastInsertId()
		if err != nil {
			t.Fatal(err)
		}
		t.Cleanup(func() { _, _ = db.Exec("DELETE FROM pos_users WHERE id = ?", id) })
		return id
	}
	own := seed(testutil.OwnerID, base+1, fixtureLocationID, "Regstaff Own", true)
	inactive := seed(testutil.OwnerID, base+2, fixtureLocationID, "Regstaff Gone", false)
	elsewhere := seed(testutil.OwnerID, base+3, fixtureLocationID+1, "Regstaff Elsewhere", true)
	other := seed(testutil.OtherBusinessID, base+4, fixtureLocationID, "Regstaff Other", true)

	picks, _, err := repo.ListStaffPicks(ctx, testutil.OwnerID, fixtureLocationID, 200, 0)
	if err != nil {
		t.Fatal(err)
	}
	ids := make([]int64, 0, len(picks))
	for _, p := range picks {
		ids = append(ids, p.POSUserID)
		if p.POSUserID == own && (p.UserID != base+1 || p.Name != "Regstaff Own") {
			t.Errorf("own staff came back as %+v", p)
		}
	}
	testutil.AssertTenantIsolation(t, ids, []int64{own}, []int64{inactive, elsewhere, other})
}
