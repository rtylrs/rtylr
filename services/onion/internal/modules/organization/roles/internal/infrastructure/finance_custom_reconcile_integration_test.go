package infrastructure_test

import (
	"context"
	"database/sql"
	"fmt"
	"os"
	"strings"
	"testing"
	"time"

	"github.com/voxire/onion/internal/testutil"
)

const customReconcileMigration = "../../../sql/schema/shared/zz_authorization_finance_custom_reconcile.sql"

// runSQLFile applies a migration statement by statement, as migrate.sh does.
func runSQLFile(t *testing.T, db *sql.DB, path string) {
	t.Helper()
	body, err := os.ReadFile(path)
	if err != nil {
		t.Fatalf("read %s: %v", path, err)
	}
	var lines []string
	for _, line := range strings.Split(string(body), "\n") {
		if !strings.HasPrefix(strings.TrimSpace(line), "--") {
			lines = append(lines, line)
		}
	}
	for _, stmt := range strings.Split(strings.Join(lines, "\n"), ";") {
		if strings.TrimSpace(stmt) == "" {
			continue
		}
		if _, err := db.Exec(stmt); err != nil {
			t.Fatalf("apply %s: %v", path, err)
		}
	}
}

// Custom finance roles that can open Reconcile because they read bank feeds or
// accounts (an Accountant role, say) may also match bank lines. System roles
// keep what the item 5 split gave them: Finance Viewer still cannot match.
func TestCustomFinanceRolesThatReconcileCanAlsoMatch(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	suffix := time.Now().UnixNano()

	customRole := func(name string, permissions ...string) int64 {
		t.Helper()
		res, err := db.ExecContext(ctx, `
			INSERT INTO authorization_roles (business_id, app_id, role_key, display_name, is_system)
			VALUES (?, 'finance', ?, ?, FALSE)`,
			testutil.OwnerID, fmt.Sprintf("custom.%s.%d", name, suffix), name)
		if err != nil {
			t.Fatalf("insert role %s: %v", name, err)
		}
		id, _ := res.LastInsertId()
		for _, p := range permissions {
			if _, err := db.ExecContext(ctx, `INSERT INTO authorization_role_permissions (role_id, permission_key) VALUES (?, ?)`, id, p); err != nil {
				t.Fatalf("grant %s to %s: %v", p, name, err)
			}
		}
		t.Cleanup(func() {
			_, _ = db.ExecContext(ctx, `DELETE FROM authorization_role_permissions WHERE role_id = ?`, id)
			_, _ = db.ExecContext(ctx, `DELETE FROM authorization_roles WHERE id = ?`, id)
		})
		return id
	}
	holds := func(roleID int64, perm string) bool {
		t.Helper()
		var n int
		if err := db.QueryRowContext(ctx, `SELECT COUNT(*) FROM authorization_role_permissions WHERE role_id = ? AND permission_key = ?`, roleID, perm).Scan(&n); err != nil {
			t.Fatalf("query: %v", err)
		}
		return n > 0
	}
	systemHolds := func(roleKey, perm string) bool {
		t.Helper()
		var n int
		if err := db.QueryRowContext(ctx, `
			SELECT COUNT(*) FROM authorization_roles r
			JOIN authorization_role_permissions rp ON rp.role_id = r.id
			WHERE r.is_system = TRUE AND r.role_key = ? AND rp.permission_key = ?`, roleKey, perm).Scan(&n); err != nil {
			t.Fatalf("query: %v", err)
		}
		return n > 0
	}

	accountant := customRole("accountant", "finance:accounts:view", "finance:reconciliation:view")
	bankClerk := customRole("bank-clerk", "finance:bank_feeds:view", "finance:reconciliation:view")
	invoicer := customRole("invoicer", "finance:invoices:create")

	runSQLFile(t, db, customReconcileMigration)
	runSQLFile(t, db, customReconcileMigration) // safe to run again

	if !holds(accountant, "finance:reconciliation:manage") || !holds(bankClerk, "finance:reconciliation:manage") {
		t.Fatal("custom roles that read accounts or bank feeds must be able to match in Reconcile")
	}
	if holds(invoicer, "finance:reconciliation:manage") || holds(invoicer, "finance:reconciliation:view") {
		t.Fatal("a custom role with no bank or account access must not gain Reconcile")
	}
	if systemHolds("finance.viewer", "finance:reconciliation:manage") {
		t.Fatal("Finance Viewer must not be able to match")
	}
}
