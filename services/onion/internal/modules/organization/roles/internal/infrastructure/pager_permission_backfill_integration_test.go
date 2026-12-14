package infrastructure_test

import (
	"context"
	"testing"

	"github.com/voxire/onion/internal/testutil"
)

func TestPOSPagerPermissionSeededOnPOSAdmin(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()

	var catalogCount int
	if err := db.QueryRowContext(ctx, `
		SELECT COUNT(*)
		FROM authorization_permission_catalog
		WHERE permission_key = 'pos:pager:manage'
		  AND app_id = 'pos'
		  AND action = 'manage'
	`).Scan(&catalogCount); err != nil {
		t.Fatalf("query catalog: %v", err)
	}
	if catalogCount != 1 {
		t.Fatalf("authorization_permission_catalog count for pos:pager:manage = %d, want 1", catalogCount)
	}

	hasPerm := func(roleKey string) bool {
		t.Helper()
		var count int
		err := db.QueryRowContext(ctx, `
			SELECT COUNT(*)
			FROM authorization_roles r
			JOIN authorization_role_permissions rp ON rp.role_id = r.id
			WHERE r.business_id = 0
			  AND r.app_id = 'pos'
			  AND r.role_key = ?
			  AND rp.permission_key = 'pos:pager:manage'
		`, roleKey).Scan(&count)
		if err != nil {
			t.Fatalf("query %s: %v", roleKey, err)
		}
		return count > 0
	}

	if !hasPerm("pos.admin") {
		t.Fatal("pos.admin must hold pos:pager:manage")
	}
	for _, roleKey := range []string{"pos.viewer", "pos.cashier", "pos.senior_cashier", "pos.location_manager"} {
		if hasPerm(roleKey) {
			t.Fatalf("%s must NOT hold pos:pager:manage by default", roleKey)
		}
	}
}
