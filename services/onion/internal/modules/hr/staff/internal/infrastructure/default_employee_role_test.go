package infrastructure_test

import (
	"context"
	"fmt"
	"testing"
	"time"

	hrcore "github.com/voxire/onion/internal/modules/hr/hr_core"
	"github.com/voxire/onion/internal/modules/hr/staff/internal/domain"
	"github.com/voxire/onion/internal/modules/hr/staff/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

// A staff record with no matching employee creates the hr_core employee row
// itself, so it has to hand out the default role as hr_core does.
func TestCreateStaff_NewEmployeeHoldsTheSystemEmployeeRole(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	core := hrcore.NewModule(ctx, db)
	repo := infrastructure.NewRepository(db)

	// hr_core seeds this role with INSERT IGNORE too, so whichever runs first
	// leaves the same row behind.
	if _, err := db.ExecContext(ctx, `
		INSERT IGNORE INTO hr_roles (owner_id, business_id, name, description, permissions, is_system)
		VALUES (?, ?, 'Employee', 'Standard employee with basic access',
		        '{"view_own_profile":true,"view_own_schedule":true,"request_time_off":true,"view_directory":true}', TRUE)`,
		testutil.BusinessID, testutil.BusinessID); err != nil {
		t.Fatalf("seed system Employee role: %v", err)
	}

	staffID, err := repo.CreateStaff(ctx, domain.StaffInput{
		OwnerID:        testutil.OwnerID,
		BusinessID:     testutil.BusinessID,
		FirstName:      "Role",
		LastName:       "Default",
		Email:          fmt.Sprintf("staff-default-role-%d@example.test", time.Now().UnixNano()),
		Role:           "cashier",
		EmploymentType: "full_time",
		Status:         "active",
		StartDate:      "2024-01-01",
	})
	if err != nil {
		t.Fatalf("CreateStaff: %v", err)
	}

	var employeeID int64
	if err := db.QueryRowContext(ctx,
		"SELECT employee_id FROM hr_staff WHERE business_id = ? AND id = ?", testutil.BusinessID, staffID).Scan(&employeeID); err != nil {
		t.Fatalf("read linked employee: %v", err)
	}
	t.Cleanup(func() {
		cleanup := context.Background()
		_, _ = db.ExecContext(cleanup, "DELETE FROM hr_employee_roles WHERE employee_id = ?", employeeID)
		_, _ = db.ExecContext(cleanup, "DELETE FROM hr_staff WHERE id = ?", staffID)
		_, _ = db.ExecContext(cleanup, "DELETE FROM hr_employees WHERE id = ?", employeeID)
	})

	var roleRows int
	var roleName string
	if err := db.QueryRowContext(ctx, `
		SELECT COUNT(*), COALESCE(MAX(r.name), '')
		FROM hr_employee_roles er
		JOIN hr_roles r ON r.id = er.role_id
		WHERE er.business_id = ? AND er.employee_id = ?`, testutil.BusinessID, employeeID).Scan(&roleRows, &roleName); err != nil {
		t.Fatalf("read employee roles: %v", err)
	}
	if roleRows != 1 || roleName != "Employee" {
		t.Fatalf("roles = %d (%q), want only Employee", roleRows, roleName)
	}

	canView, err := core.HasPermission(ctx, testutil.BusinessID, employeeID, "view_directory")
	if err != nil {
		t.Fatalf("HasPermission view_directory: %v", err)
	}
	if !canView {
		t.Error("expected an employee created from a staff record to hold view_directory")
	}
}
