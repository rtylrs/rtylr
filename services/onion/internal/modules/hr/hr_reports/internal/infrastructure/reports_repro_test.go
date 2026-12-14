package infrastructure_test

import (
	"context"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/hr/hr_reports/internal/domain"
	"github.com/voxire/onion/internal/modules/hr/hr_reports/internal/infrastructure"
	"github.com/voxire/onion/internal/testutil"
)

func TestAllReports_MixedEmployeesAndTenantIsolation(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()

	const bizA int64 = 992301
	const bizB int64 = 992302

	cleanup := func() {
		tables := []string{
			"hr_timesheets",
			"hr_overtime_requests",
			"hr_payroll_entries",
			"hr_payroll_runs",
			"hr_leave_requests",
			"hr_leave_balances",
			"hr_leave_types",
			"hr_attendance_records",
			"hr_employees",
			"hr_departments",
			"hr_locations",
		}
		for _, tbl := range tables {
			_, _ = db.ExecContext(ctx, "DELETE FROM "+tbl+" WHERE business_id IN (?, ?)", bizA, bizB)
		}
	}
	cleanup()
	t.Cleanup(cleanup)

	// Seed bizA: 1 department, 1 location, 1 employee with both, 1 employee without either (created today).
	res, err := db.ExecContext(ctx, `INSERT INTO hr_departments (owner_id, business_id, name) VALUES (?, ?, 'Cafe Ops')`, bizA, bizA)
	if err != nil {
		t.Fatalf("insert dept A: %v", err)
	}
	deptA, _ := res.LastInsertId()

	res, err = db.ExecContext(ctx, `INSERT INTO hr_locations (owner_id, business_id, name, timezone) VALUES (?, ?, 'Hamra', 'Asia/Beirut')`, bizA, bizA)
	if err != nil {
		t.Fatalf("insert loc A: %v", err)
	}
	locA, _ := res.LastInsertId()

	res, err = db.ExecContext(ctx, `
		INSERT INTO hr_employees (owner_id, business_id, department_id, location_id, first_name, last_name, email, employment_type, status)
		VALUES (?, ?, ?, ?, 'Nadia', 'Assigned', 'nadia.t923@example.com', 'full_time', 'active')`,
		bizA, bizA, deptA, locA)
	if err != nil {
		t.Fatalf("insert emp A1: %v", err)
	}
	empA1, _ := res.LastInsertId()

	res, err = db.ExecContext(ctx, `
		INSERT INTO hr_employees (owner_id, business_id, department_id, location_id, first_name, last_name, email, employment_type, status)
		VALUES (?, ?, NULL, NULL, 'Jad', 'Unassigned', 'jad.t923@example.com', 'part_time', 'active')`,
		bizA, bizA)
	if err != nil {
		t.Fatalf("insert emp A2: %v", err)
	}
	_, _ = res.LastInsertId()

	// Seed bizB for two-business isolation.
	res, err = db.ExecContext(ctx, `INSERT INTO hr_departments (owner_id, business_id, name) VALUES (?, ?, 'Other Biz Dept')`, bizB, bizB)
	if err != nil {
		t.Fatalf("insert dept B: %v", err)
	}
	deptB, _ := res.LastInsertId()
	if _, err := db.ExecContext(ctx, `
		INSERT INTO hr_employees (owner_id, business_id, department_id, location_id, first_name, last_name, email, employment_type, status)
		VALUES (?, ?, ?, NULL, 'Other', 'Tenant', 'other.t923@example.com', 'full_time', 'active')`,
		bizB, bizB, deptB); err != nil {
		t.Fatalf("insert emp B: %v", err)
	}

	// Dates matching Portal's default 30-day window ending today (parsed as midnight UTC).
	now := time.Now().UTC()
	today := time.Date(now.Year(), now.Month(), now.Day(), 0, 0, 0, 0, time.UTC)
	thirtyDaysAgo := today.AddDate(0, 0, -30)
	params := domain.ReportParams{
		BusinessID: bizA,
		DateFrom:   thirtyDaysAgo,
		DateTo:     today,
	}

	// Attendance record for A1 inside period.
	if _, err := db.ExecContext(ctx, `
		INSERT INTO hr_attendance_records (owner_id, business_id, employee_id, location_id, date, status, is_late, late_minutes, duration_minutes)
		VALUES (?, ?, ?, ?, ?, 'present', FALSE, 0, 480)`,
		bizA, bizA, empA1, locA, today.AddDate(0, 0, -2).Format("2006-01-02")); err != nil {
		t.Fatalf("insert attendance: %v", err)
	}

	// Leave type, balance, and approved request overlapping period.
	res, err = db.ExecContext(ctx, `
		INSERT INTO hr_leave_types (owner_id, business_id, name, is_active)
		VALUES (?, ?, 'Annual Leave', TRUE)`, bizA, bizA)
	if err != nil {
		t.Fatalf("insert leave type: %v", err)
	}
	leaveTypeA, _ := res.LastInsertId()
	if _, err := db.ExecContext(ctx, `
		INSERT INTO hr_leave_balances (owner_id, business_id, employee_id, leave_type_id, year, entitled_days, used_days, pending_days)
		VALUES (?, ?, ?, ?, ?, 15, 2, 0)`,
		bizA, bizA, empA1, leaveTypeA, today.Year()); err != nil {
		t.Fatalf("insert leave balance: %v", err)
	}
	if _, err := db.ExecContext(ctx, `
		INSERT INTO hr_leave_requests (owner_id, business_id, employee_id, leave_type_id, start_date, end_date, total_days, status)
		VALUES (?, ?, ?, ?, ?, ?, 2, 'approved')`,
		bizA, bizA, empA1, leaveTypeA,
		today.AddDate(0, 0, -5).Format("2006-01-02"),
		today.AddDate(0, 0, -4).Format("2006-01-02")); err != nil {
		t.Fatalf("insert leave request: %v", err)
	}

	// Payroll: one run inside period (1000) and one run OUTSIDE period (5000).
	res, err = db.ExecContext(ctx, `
		INSERT INTO hr_payroll_runs (owner_id, business_id, period_start, period_end, status, created_by)
		VALUES (?, ?, ?, ?, 'approved', ?)`,
		bizA, bizA,
		today.AddDate(0, 0, -14).Format("2006-01-02"),
		today.AddDate(0, 0, -1).Format("2006-01-02"),
		bizA)
	if err != nil {
		t.Fatalf("insert payroll run in-period: %v", err)
	}
	runIn, _ := res.LastInsertId()
	if _, err := db.ExecContext(ctx, `
		INSERT INTO hr_payroll_entries (owner_id, business_id, payroll_run_id, employee_id, base_pay, overtime_pay, bonuses, deductions, net_pay, hours_worked, overtime_hours)
		VALUES (?, ?, ?, ?, 1000, 0, 0, 0, 1000, 80, 0)`,
		bizA, bizA, runIn, empA1); err != nil {
		t.Fatalf("insert payroll entry in-period: %v", err)
	}

	res, err = db.ExecContext(ctx, `
		INSERT INTO hr_payroll_runs (owner_id, business_id, period_start, period_end, status, created_by)
		VALUES (?, ?, ?, ?, 'approved', ?)`,
		bizA, bizA,
		today.AddDate(-1, 0, -14).Format("2006-01-02"),
		today.AddDate(-1, 0, -1).Format("2006-01-02"),
		bizA)
	if err != nil {
		t.Fatalf("insert payroll run out-of-period: %v", err)
	}
	runOut, _ := res.LastInsertId()
	if _, err := db.ExecContext(ctx, `
		INSERT INTO hr_payroll_entries (owner_id, business_id, payroll_run_id, employee_id, base_pay, overtime_pay, bonuses, deductions, net_pay, hours_worked, overtime_hours)
		VALUES (?, ?, ?, ?, 5000, 0, 0, 0, 5000, 160, 0)`,
		bizA, bizA, runOut, empA1); err != nil {
		t.Fatalf("insert payroll entry out-of-period: %v", err)
	}

	// Overtime request inside period.
	if _, err := db.ExecContext(ctx, `
		INSERT INTO hr_overtime_requests (owner_id, business_id, employee_id, date, planned_extra_minutes, multiplier_applied, status)
		VALUES (?, ?, ?, ?, 90, 1.5, 'approved')`,
		bizA, bizA, empA1, today.AddDate(0, 0, -3).Format("2006-01-02")); err != nil {
		t.Fatalf("insert overtime: %v", err)
	}

	// Timesheet inside period.
	if _, err := db.ExecContext(ctx, `
		INSERT INTO hr_timesheets (owner_id, business_id, employee_id, period_start, period_end, total_minutes, status)
		VALUES (?, ?, ?, ?, ?, 2400, 'approved')`,
		bizA, bizA, empA1,
		today.AddDate(0, 0, -10).Format("2006-01-02"),
		today.AddDate(0, 0, -3).Format("2006-01-02")); err != nil {
		t.Fatalf("insert timesheet: %v", err)
	}

	t.Run("headcount includes assigned and unassigned employees created on dateTo", func(t *testing.T) {
		rows, err := repo.GenerateHeadcountReport(ctx, bizA, params)
		if err != nil {
			t.Fatalf("GenerateHeadcountReport: %v", err)
		}
		if len(rows) != 2 {
			t.Fatalf("headcount rows = %d (%+v), want 2 (assigned + unassigned)", len(rows), rows)
		}
		for _, row := range rows {
			if row["department"] == "Other Biz Dept" {
				t.Fatalf("cross-business leak in headcount: %+v", row)
			}
		}
	})

	t.Run("attendance_summary returns both bizA employees without bizB leak", func(t *testing.T) {
		rows, err := repo.GenerateAttendanceSummaryReport(ctx, bizA, params)
		if err != nil {
			t.Fatalf("GenerateAttendanceSummaryReport: %v", err)
		}
		if len(rows) != 2 {
			t.Fatalf("attendance rows = %d (%+v), want 2", len(rows), rows)
		}
	})

	t.Run("leave_summary returns bizA rows and counts requests overlapping period", func(t *testing.T) {
		rows, err := repo.GenerateLeaveSummaryReport(ctx, bizA, params)
		if err != nil {
			t.Fatalf("GenerateLeaveSummaryReport: %v", err)
		}
		if len(rows) != 2 {
			t.Fatalf("leave_summary rows = %d (%+v), want 2 (2 employees x 1 active leave type)", len(rows), rows)
		}
		var foundA1 bool
		for _, row := range rows {
			if row["employee_id"] == empA1 {
				foundA1 = true
				if row["requests_in_period"] != int64(1) {
					t.Fatalf("A1 requests_in_period = %#v, want 1", row["requests_in_period"])
				}
			}
		}
		if !foundA1 {
			t.Fatalf("empA1 not found in leave_summary: %+v", rows)
		}
	})

	t.Run("payroll_summary sums only runs within dateFrom..dateTo", func(t *testing.T) {
		rows, err := repo.GeneratePayrollSummaryReport(ctx, bizA, params)
		if err != nil {
			t.Fatalf("GeneratePayrollSummaryReport: %v", err)
		}
		if len(rows) != 2 {
			t.Fatalf("payroll rows = %d (%+v), want 2", len(rows), rows)
		}
		for _, row := range rows {
			if row["employee_id"] == empA1 {
				if row["total_base_pay"] != "1000.00" {
					t.Fatalf("A1 total_base_pay = %#v, want 1000.00 (out-of-period 5000 leaked!)", row["total_base_pay"])
				}
			}
		}
	})

	t.Run("overtime_summary returns both bizA employees", func(t *testing.T) {
		rows, err := repo.GenerateOvertimeSummaryReport(ctx, bizA, params)
		if err != nil {
			t.Fatalf("GenerateOvertimeSummaryReport: %v", err)
		}
		if len(rows) != 2 {
			t.Fatalf("overtime rows = %d (%+v), want 2", len(rows), rows)
		}
	})

	t.Run("timesheet_summary returns both bizA employees", func(t *testing.T) {
		rows, err := repo.GenerateTimesheetSummaryReport(ctx, bizA, params)
		if err != nil {
			t.Fatalf("GenerateTimesheetSummaryReport: %v", err)
		}
		if len(rows) != 2 {
			t.Fatalf("timesheet rows = %d (%+v), want 2", len(rows), rows)
		}
	})
}
