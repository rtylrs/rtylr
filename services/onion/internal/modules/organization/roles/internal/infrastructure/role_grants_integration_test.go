package infrastructure_test

import (
	"context"
	"fmt"
	"maps"
	"slices"
	"testing"
	"time"

	"github.com/voxire/onion/internal/testutil"
)

const (
	financeTaxMigration  = "../../../sql/schema/shared/zz_authorization_finance_tax.sql"
	recruitJobsMigration = "../../../sql/schema/shared/zz_authorization_recruit_jobs.sql"
)

// The grants reach the built-in roles every business shares. A role a business
// made keeps exactly what it was given, even one named like a built-in role.
func TestRoleGrantsReachOnlyBuiltInRoles(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()

	custom := func(app, key string, permissions ...string) {
		t.Helper()
		res, err := db.ExecContext(ctx, `
			INSERT INTO authorization_roles (business_id, app_id, role_key, display_name, is_system)
			VALUES (?, ?, ?, ?, FALSE)`, testutil.OwnerID, app, key, key)
		if err != nil {
			t.Fatalf("insert role %s: %v", key, err)
		}
		id, _ := res.LastInsertId()
		t.Cleanup(func() {
			_, _ = db.ExecContext(ctx, `DELETE FROM authorization_role_permissions WHERE role_id = ?`, id)
			_, _ = db.ExecContext(ctx, `DELETE FROM authorization_roles WHERE id = ?`, id)
		})
		for _, p := range permissions {
			if _, err := db.ExecContext(ctx, `INSERT INTO authorization_role_permissions (role_id, permission_key) VALUES (?, ?)`, id, p); err != nil {
				t.Fatalf("grant %s to %s: %v", p, key, err)
			}
		}
	}
	// Every grant of every role, as "<business>/<role> <permission>".
	grants := func(builtIn bool) map[string]bool {
		t.Helper()
		rows, err := db.QueryContext(ctx, `
			SELECT CONCAT(r.business_id, '/', r.role_key, ' ', rp.permission_key)
			FROM authorization_roles r
			JOIN authorization_role_permissions rp ON rp.role_id = r.id
			WHERE (r.business_id = 0 AND r.is_system = TRUE) = ?`, builtIn)
		if err != nil {
			t.Fatalf("list grants: %v", err)
		}
		defer rows.Close()
		out := map[string]bool{}
		for rows.Next() {
			var grant string
			if err := rows.Scan(&grant); err != nil {
				t.Fatalf("scan grant: %v", err)
			}
			out[grant] = true
		}
		if err := rows.Err(); err != nil {
			t.Fatalf("list grants: %v", err)
		}
		return out
	}

	suffix := time.Now().UnixNano()
	custom("finance", "finance.manager", "finance:reports:view")
	custom("recruit", "recruit.recruiter", "recruit:jobs:view")
	custom("recruit", fmt.Sprintf("custom.postings.%d", suffix), "recruit:jobs:view", "recruit:jobs:manage")

	customBefore := grants(false)
	runSQLFile(t, db, financeTaxMigration)
	runSQLFile(t, db, recruitJobsMigration)
	once := grants(true)
	runSQLFile(t, db, financeTaxMigration)
	runSQLFile(t, db, recruitJobsMigration)

	if twice := grants(true); !maps.Equal(once, twice) {
		t.Error("applying the grants a second time changed the built-in roles")
	}
	if customAfter := grants(false); !maps.Equal(customBefore, customAfter) {
		t.Errorf("roles businesses made changed: before %d grants, after %d", len(customBefore), len(customAfter))
	}

	for _, tc := range []struct {
		role      string
		prefix    string
		want, not []string
	}{
		{"finance.manager", "finance:tax", []string{"configure"}, nil},
		{"finance.viewer", "finance:tax", nil, []string{"configure"}},
		{"recruit.admin", "recruit:jobs", []string{"view", "create", "manage", "publish"}, nil},
		{"recruit.manager", "recruit:jobs", []string{"view", "create", "manage", "publish"}, nil},
		{"recruit.recruiter", "recruit:jobs", []string{"view", "create"}, []string{"manage", "publish"}},
		{"recruit.viewer", "recruit:jobs", []string{"view"}, []string{"create", "manage", "publish"}},
	} {
		holds := func(action string) bool { return once[fmt.Sprintf("0/%s %s:%s", tc.role, tc.prefix, action)] }
		if i := slices.IndexFunc(tc.want, func(a string) bool { return !holds(a) }); i >= 0 {
			t.Errorf("%s lacks %s:%s", tc.role, tc.prefix, tc.want[i])
		}
		if i := slices.IndexFunc(tc.not, holds); i >= 0 {
			t.Errorf("%s holds %s:%s", tc.role, tc.prefix, tc.not[i])
		}
	}
}
