package infrastructure_test

import (
	"context"
	"testing"

	"github.com/voxire/onion/internal/testutil"
)

// The Employee role is self-service: requesting leave is part of it. Requests
// are scoped to the caller's own employee record, so this never shows anyone
// else's leave. Approving stays with HR Manager and HR Admin.
func TestEmployeeRoleCanRequestLeaveButNotApprove(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()

	count := func(perm string) int {
		t.Helper()
		var n int
		if err := db.QueryRowContext(ctx, `
			SELECT COUNT(*)
			FROM authorization_roles r
			JOIN authorization_role_permissions rp ON rp.role_id = r.id
			WHERE r.app_id = 'hr' AND r.is_system = TRUE AND r.role_key = 'hr.employee'
			  AND rp.permission_key = ?
		`, perm).Scan(&n); err != nil {
			t.Fatalf("query %s: %v", perm, err)
		}
		return n
	}
	var roles int
	if err := db.QueryRowContext(ctx, `SELECT COUNT(*) FROM authorization_roles WHERE app_id = 'hr' AND is_system = TRUE AND role_key = 'hr.employee'`).Scan(&roles); err != nil {
		t.Fatalf("count employee roles: %v", err)
	}
	if roles == 0 {
		t.Fatal("no system Employee role seeded")
	}
	if got := count("hr:time_off:request"); got != roles {
		t.Fatalf("Employee roles holding hr:time_off:request = %d of %d", got, roles)
	}
	if got := count("hr:time_off:approve"); got != 0 {
		t.Fatalf("Employee roles holding hr:time_off:approve = %d, want 0", got)
	}
}
