package infrastructure_test

import (
	"context"
	"testing"

	"github.com/voxire/onion/internal/testutil"
)

func TestFinanceReconciliationPermissionsSeededOnSystemRoles(t *testing.T) {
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

	for _, role := range []string{"finance.manager", "finance.admin"} {
		if !hasPerm(role, "finance:reconciliation:view") || !hasPerm(role, "finance:reconciliation:manage") {
			t.Fatalf("%s must hold finance:reconciliation:view and finance:reconciliation:manage", role)
		}
	}
	if !hasPerm("finance.viewer", "finance:reconciliation:view") {
		t.Fatal("finance.viewer must hold finance:reconciliation:view")
	}
	if hasPerm("finance.viewer", "finance:reconciliation:manage") {
		t.Fatal("finance.viewer must NOT hold finance:reconciliation:manage")
	}
}
