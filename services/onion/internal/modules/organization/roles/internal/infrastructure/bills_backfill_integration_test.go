package infrastructure_test

import (
	"context"
	"testing"

	"github.com/voxire/onion/internal/testutil"
)

func TestFinanceBillsPermissionsSeededOnSystemRoles(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()

	hasPerm := func(roleKey, perm string) bool {
		t.Helper()
		var count int
		err := db.QueryRowContext(ctx, `
			SELECT COUNT(*)
			FROM authorization_roles r
			JOIN authorization_role_permissions rp ON rp.role_id = r.id
			WHERE r.business_id = 0
			  AND r.app_id = 'finance'
			  AND r.role_key = ?
			  AND rp.permission_key = ?
		`, roleKey, perm).Scan(&count)
		if err != nil {
			t.Fatalf("query %s/%s: %v", roleKey, perm, err)
		}
		return count > 0
	}

	if !hasPerm("finance.manager", "finance:bills:view") || !hasPerm("finance.manager", "finance:bills:manage") {
		t.Fatal("finance.manager must hold finance:bills:view and finance:bills:manage")
	}
	if !hasPerm("finance.admin", "finance:bills:view") || !hasPerm("finance.admin", "finance:bills:manage") {
		t.Fatal("finance.admin must hold finance:bills:view and finance:bills:manage")
	}
	if !hasPerm("finance.viewer", "finance:bills:view") {
		t.Fatal("finance.viewer must hold finance:bills:view")
	}
	if hasPerm("finance.viewer", "finance:bills:manage") {
		t.Fatal("finance.viewer must NOT hold finance:bills:manage")
	}
}
