package application

import (
	"context"
	"database/sql"
	"fmt"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/hr/hr_core/internal/domain"
	"github.com/voxire/onion/internal/testutil"
)

// roleNamesOf lists the HR roles an employee holds, in name order.
func roleNamesOf(t *testing.T, db *sql.DB, businessID, employeeID int64) []string {
	t.Helper()
	rows, err := db.QueryContext(context.Background(), `
		SELECT r.name
		FROM hr_employee_roles er
		JOIN hr_roles r ON r.id = er.role_id
		WHERE er.business_id = ? AND er.employee_id = ?
		ORDER BY r.name`, businessID, employeeID)
	if err != nil {
		t.Fatalf("read employee roles: %v", err)
	}
	defer rows.Close()

	names := []string{}
	for rows.Next() {
		var name string
		if err := rows.Scan(&name); err != nil {
			t.Fatalf("scan role name: %v", err)
		}
		names = append(names, name)
	}
	if err := rows.Err(); err != nil {
		t.Fatalf("read employee roles: %v", err)
	}
	return names
}

func removeEmployeeWithRoles(t *testing.T, db *sql.DB, employeeID int64) {
	t.Helper()
	t.Cleanup(func() {
		ctx := context.Background()
		_, _ = db.ExecContext(ctx, "DELETE FROM hr_employee_roles WHERE employee_id = ?", employeeID)
		_, _ = db.ExecContext(ctx, "DELETE FROM hr_leave_balances WHERE employee_id = ?", employeeID)
		_, _ = db.ExecContext(ctx, "DELETE FROM hr_employee_invites WHERE employee_id = ?", employeeID)
		_, _ = db.ExecContext(ctx, "DELETE FROM hr_employees WHERE id = ?", employeeID)
	})
}

// insertRolelessEmployee writes an employee row the way it existed before
// employees were given a default role: no hr_employee_roles row at all.
func insertRolelessEmployee(t *testing.T, db *sql.DB, businessID int64, label string) int64 {
	t.Helper()
	result, err := db.ExecContext(context.Background(), `
		INSERT INTO hr_employees (owner_id, business_id, first_name, last_name, email, status)
		VALUES (?, ?, ?, 'Roleless', ?, 'active')`,
		businessID, businessID, label, fmt.Sprintf("%s-%d@example.test", label, time.Now().UnixNano()))
	if err != nil {
		t.Fatalf("insert employee: %v", err)
	}
	employeeID, err := result.LastInsertId()
	if err != nil {
		t.Fatalf("employee id: %v", err)
	}
	removeEmployeeWithRoles(t, db, employeeID)
	return employeeID
}

func assertHoldsOnlyTheEmployeeRole(t *testing.T, svc *Service, db *sql.DB, employeeID int64) {
	t.Helper()
	ctx := context.Background()

	if got := roleNamesOf(t, db, testutil.BusinessID, employeeID); len(got) != 1 || got[0] != "Employee" {
		t.Fatalf("roles = %v, want only Employee", got)
	}
	canView, err := svc.HasPermission(ctx, testutil.BusinessID, employeeID, permissionViewDirectory)
	if err != nil {
		t.Fatalf("HasPermission view_directory: %v", err)
	}
	if !canView {
		t.Error("expected the default role to grant view_directory")
	}
	canManageEmployees, err := svc.HasPermission(ctx, testutil.BusinessID, employeeID, permissionManageEmployees)
	if err != nil {
		t.Fatalf("HasPermission manage_employees: %v", err)
	}
	if canManageEmployees {
		t.Error("the default role must not grant manage_employees")
	}
}

// The reproduction of the staff directory refusal: a member provisioned from a
// business membership held no HR role, so view_directory was denied.
func TestDefaultEmployeeRole_AgainstMySQL_ProvisionedMemberHoldsTheEmployeeRole(t *testing.T) {
	svc, db := openGatedService(t)
	ctx := context.Background()
	userID := time.Now().UnixNano()
	email := fmt.Sprintf("provisioned-%d@example.test", userID)

	if err := svc.SeedDefaultRoles(ctx, testutil.BusinessID); err != nil {
		t.Fatalf("SeedDefaultRoles: %v", err)
	}
	if err := svc.EnsureEmployeeForUser(ctx, testutil.BusinessID, userID, "Ada", "Lovelace", email); err != nil {
		t.Fatalf("EnsureEmployeeForUser: %v", err)
	}
	employeeID, err := svc.GetEmployeeIDByUserID(ctx, testutil.BusinessID, userID)
	if err != nil {
		t.Fatalf("GetEmployeeIDByUserID: %v", err)
	}
	removeEmployeeWithRoles(t, db, employeeID)

	assertHoldsOnlyTheEmployeeRole(t, svc, db, employeeID)

	if err := svc.EnsureEmployeeForUser(ctx, testutil.BusinessID, userID, "Ada", "Lovelace", email); err != nil {
		t.Fatalf("EnsureEmployeeForUser a second time: %v", err)
	}
	assertHoldsOnlyTheEmployeeRole(t, svc, db, employeeID)
}

func TestDefaultEmployeeRole_AgainstMySQL_CreatedEmployeeHoldsTheEmployeeRole(t *testing.T) {
	svc, db := openGatedService(t)
	ctx := context.Background()

	created, err := svc.CreateEmployee(ctx, testutil.BusinessID, domain.EmployeeRecord{
		FirstName: "Created", LastName: "Default",
		Email: fmt.Sprintf("created-%d@example.test", time.Now().UnixNano()),
	})
	if err != nil {
		t.Fatalf("CreateEmployee: %v", err)
	}
	removeEmployeeWithRoles(t, db, created.ID)

	assertHoldsOnlyTheEmployeeRole(t, svc, db, created.ID)
}

func TestDefaultEmployeeRole_AgainstMySQL_InvitedEmployeeHoldsTheEmployeeRole(t *testing.T) {
	svc, db := openGatedService(t)
	ctx := context.Background()
	email := fmt.Sprintf("invited-%d@example.test", time.Now().UnixNano())

	if err := svc.SeedDefaultRoles(ctx, testutil.BusinessID); err != nil {
		t.Fatalf("SeedDefaultRoles: %v", err)
	}
	if _, err := svc.InviteEmployee(ctx, testutil.BusinessID, domain.EmployeeRecord{
		FirstName: "Invited", LastName: "Default", Email: email,
	}); err != nil {
		t.Fatalf("InviteEmployee: %v", err)
	}
	var employeeID int64
	if err := db.QueryRowContext(ctx,
		"SELECT id FROM hr_employees WHERE business_id = ? AND email = ?", testutil.BusinessID, email).Scan(&employeeID); err != nil {
		t.Fatalf("read invited employee: %v", err)
	}
	removeEmployeeWithRoles(t, db, employeeID)

	assertHoldsOnlyTheEmployeeRole(t, svc, db, employeeID)
}

// A role an administrator already chose is the employee's role: the default
// must not be added on top of it.
func TestDefaultEmployeeRole_AgainstMySQL_ExistingRoleIsLeftAlone(t *testing.T) {
	svc, db := openGatedService(t)
	ctx := context.Background()

	if err := svc.SeedDefaultRoles(ctx, testutil.BusinessID); err != nil {
		t.Fatalf("SeedDefaultRoles: %v", err)
	}
	employeeID := insertRolelessEmployee(t, db, testutil.BusinessID, "manager")
	roles, err := svc.ListRoles(ctx, testutil.BusinessID)
	if err != nil {
		t.Fatalf("ListRoles: %v", err)
	}
	for _, role := range roles {
		if role.Name == "Manager" {
			if err := svc.AssignRole(ctx, testutil.BusinessID, employeeID, role.ID); err != nil {
				t.Fatalf("AssignRole: %v", err)
			}
		}
	}

	if err := svc.repo.AssignDefaultEmployeeRole(ctx, testutil.BusinessID, employeeID); err != nil {
		t.Fatalf("AssignDefaultEmployeeRole: %v", err)
	}

	if got := roleNamesOf(t, db, testutil.BusinessID, employeeID); len(got) != 1 || got[0] != "Manager" {
		t.Fatalf("roles = %v, want only Manager", got)
	}
}

// Only the business's own system Employee role is the default. A business that
// has none, or only a custom role of the same name, gets no assignment, and a
// caller cannot reach an employee through another business's ID.
func TestDefaultEmployeeRole_AgainstMySQL_NeedsTheSystemRoleOfTheSameBusiness(t *testing.T) {
	svc, db := openGatedService(t)
	ctx := context.Background()
	otherBusinessID := 900000000 + time.Now().UnixNano()%1000000

	if err := svc.SeedDefaultRoles(ctx, testutil.BusinessID); err != nil {
		t.Fatalf("SeedDefaultRoles: %v", err)
	}
	if _, err := svc.CreateRole(ctx, otherBusinessID, domain.RoleRecord{Name: "Employee", Permissions: `{"view_directory":true}`}); err != nil {
		t.Fatalf("CreateRole: %v", err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(context.Background(), "DELETE FROM hr_roles WHERE business_id = ?", otherBusinessID)
	})
	employeeID := insertRolelessEmployee(t, db, otherBusinessID, "elsewhere")

	if err := svc.repo.AssignDefaultEmployeeRole(ctx, otherBusinessID, employeeID); err != nil {
		t.Fatalf("AssignDefaultEmployeeRole without a system role: %v", err)
	}
	if err := svc.repo.AssignDefaultEmployeeRole(ctx, testutil.BusinessID, employeeID); err != nil {
		t.Fatalf("AssignDefaultEmployeeRole through another business: %v", err)
	}

	var roleRows int
	if err := db.QueryRowContext(ctx,
		"SELECT COUNT(*) FROM hr_employee_roles WHERE employee_id = ?", employeeID).Scan(&roleRows); err != nil {
		t.Fatalf("count employee roles: %v", err)
	}
	if roleRows != 0 {
		t.Fatalf("role rows = %d, want none", roleRows)
	}
}
