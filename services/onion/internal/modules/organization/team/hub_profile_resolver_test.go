package team_test

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/organization/team"
	"github.com/voxire/onion/internal/platform/hubprofile"
	"github.com/voxire/onion/internal/testutil"
)

const (
	resolverBusinessA int64 = 991410
	resolverBusinessB int64 = 991420
)

func seedResolverBusiness(t *testing.T, db *sql.DB, businessID int64) {
	t.Helper()
	label := fmt.Sprintf("resolver-%d", businessID)
	if _, err := db.ExecContext(context.Background(), `INSERT INTO businesses (id, name, slug, owner_id) VALUES (?, ?, ?, ?)`, businessID, label, label, businessID); err != nil {
		t.Fatalf("seed business: %v", err)
	}
	t.Cleanup(func() {
		if _, err := db.ExecContext(context.Background(), "DELETE FROM businesses WHERE id = ?", businessID); err != nil {
			t.Errorf("cleanup business: %v", err)
		}
	})
}

func seedResolverPerson(t *testing.T, db *sql.DB, businessID int64, memberStatus, provisioning string) int64 {
	t.Helper()
	ctx := context.Background()
	res, err := db.ExecContext(ctx, `INSERT INTO users (full_name, email, password_hash, business_id) VALUES ('Resolver Person', ?, 'hash', ?)`,
		fmt.Sprintf("resolver-%d@example.test", time.Now().UnixNano()), businessID)
	if err != nil {
		t.Fatalf("seed user: %v", err)
	}
	userID, err := res.LastInsertId()
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() {
		for _, query := range []string{
			"DELETE FROM user_provisioning_states WHERE user_id = ?",
			"DELETE FROM authorization_business_members WHERE user_id = ?",
			"DELETE FROM users WHERE id = ?",
		} {
			if _, err := db.ExecContext(ctx, query, userID); err != nil {
				t.Errorf("cleanup %q: %v", query, err)
			}
		}
	})
	if _, err := db.ExecContext(ctx, `INSERT INTO authorization_business_members (business_id, user_id, member_type, status) VALUES (?, ?, 'member', ?)`, businessID, userID, memberStatus); err != nil {
		t.Fatalf("seed member: %v", err)
	}
	if _, err := db.ExecContext(ctx, `INSERT INTO user_provisioning_states (user_id, business_id, mode, state, email_verified, password_change_required, mfa_required, mfa_enrolled) VALUES (?, ?, 'invitation', ?, TRUE, FALSE, FALSE, FALSE)`, userID, businessID, provisioning); err != nil {
		t.Fatalf("seed provisioning: %v", err)
	}
	return userID
}

// An account that is not an active member of the business is told apart from an
// account that does not exist: signing in depends on the difference.
func TestHubProfileResolverSaysWhoIsNotInTheBusiness(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	seedResolverBusiness(t, db, resolverBusinessA)
	seedResolverBusiness(t, db, resolverBusinessB)
	member := seedResolverPerson(t, db, resolverBusinessA, "active", "active")
	invited := seedResolverPerson(t, db, resolverBusinessA, "pending", "pending_invitation")
	elsewhere := seedResolverPerson(t, db, resolverBusinessB, "active", "active")
	resolver := team.NewHubProfileResolver(team.NewModule(ctx, db).Service())

	if profile, err := resolver.GetProfile(ctx, member, resolverBusinessA); err != nil || profile.ID != member {
		t.Errorf("active member: profile %d, err = %v", profile.ID, err)
	}
	for name, userID := range map[string]int64{"only in another business": elsewhere, "has not accepted the invitation": invited} {
		_, err := resolver.GetProfile(ctx, userID, resolverBusinessA)
		if !errors.Is(err, hubprofile.ErrNotInBusiness) || errors.Is(err, hubprofile.ErrUserNotFound) {
			t.Errorf("%s: err = %v, want ErrNotInBusiness only", name, err)
		}
		if err == nil || err.Error() == hubprofile.ErrNotInBusiness.Error() {
			t.Errorf("%s: err = %v, want the original error inside", name, err)
		}
	}
	if _, err := resolver.GetProfile(ctx, 999999999, resolverBusinessA); !errors.Is(err, hubprofile.ErrUserNotFound) {
		t.Errorf("no such account: err = %v, want ErrUserNotFound", err)
	}
}
