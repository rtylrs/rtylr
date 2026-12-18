//go:build integration

package infrastructure_test

import (
	"context"
	"testing"

	"github.com/voxire/onion/internal/modules/hr/hr_shifts/internal/domain"
	"github.com/voxire/onion/internal/modules/hr/hr_shifts/internal/infrastructure"
	"github.com/voxire/onion/internal/platform/testutil"
)

func TestMyScheduleRepository_IsolatesStaffPublishedAndBusiness(t *testing.T) {
	db := testutil.OpenDB(t)
	repo := infrastructure.NewRepository(db)
	ctx := context.Background()

	const (
		bizID       int64 = 94101
		otherBizID  int64 = 94102
		staffA      int64 = 94201
		staffB      int64 = 94202
		empA        int64 = 94301
		empB        int64 = 94302
		weekStart         = "2026-12-07"
		weekEnd           = "2026-12-14"
	)

	// Attendance shifts: staffA inside week, staffA outside week, staffB inside week, otherBiz inside week.
	sAIn, err := repo.CreateShift(ctx, bizID, domain.ShiftRecord{
		StaffID: staffA, Date: "2026-12-08", StartTime: "09:00:00", EndTime: "17:00:00", Status: "scheduled", Color: "#4CAF50",
	})
	if err != nil {
		t.Fatalf("create sAIn: %v", err)
	}
	if _, err := repo.CreateShift(ctx, bizID, domain.ShiftRecord{
		StaffID: staffA, Date: "2026-12-14", StartTime: "09:00:00", EndTime: "17:00:00", Status: "scheduled",
	}); err != nil {
		t.Fatalf("create sAOut: %v", err)
	}
	if _, err := repo.CreateShift(ctx, bizID, domain.ShiftRecord{
		StaffID: staffB, Date: "2026-12-08", StartTime: "10:00:00", EndTime: "18:00:00", Status: "scheduled",
	}); err != nil {
		t.Fatalf("create sBIn: %v", err)
	}
	if _, err := repo.CreateShift(ctx, otherBizID, domain.ShiftRecord{
		StaffID: staffA, Date: "2026-12-08", StartTime: "09:00:00", EndTime: "17:00:00", Status: "scheduled",
	}); err != nil {
		t.Fatalf("create otherBiz: %v", err)
	}

	gotShifts, err := repo.ListStaffShiftsInRange(ctx, bizID, staffA, weekStart, weekEnd)
	if err != nil {
		t.Fatalf("ListStaffShiftsInRange: %v", err)
	}
	if len(gotShifts) != 1 || gotShifts[0].ID != sAIn.ID {
		t.Fatalf("got shifts %+v, want only ID=%d", gotShifts, sAIn.ID)
	}

	// Roster template + assignments: empA published, empA unpublished, empB published, otherBiz published.
	tpl, err := repo.CreateShift(ctx, bizID, domain.ShiftRecord{
		Name: "Opening", LocationID: 1, StartTime: "07:00:00", EndTime: "15:00:00", Color: "#2563EB",
	})
	if err != nil {
		t.Fatalf("create template: %v", err)
	}
	otherTpl, err := repo.CreateShift(ctx, otherBizID, domain.ShiftRecord{
		Name: "OtherBiz", LocationID: 1, StartTime: "07:00:00", EndTime: "15:00:00", Color: "#EF4444",
	})
	if err != nil {
		t.Fatalf("create other template: %v", err)
	}

	aPub, err := repo.CreateShiftAssignment(ctx, bizID, domain.ShiftAssignmentRecord{
		EmployeeID: empA, ShiftID: tpl.ID, Date: "2026-12-09",
	})
	if err != nil {
		t.Fatalf("create aPub: %v", err)
	}
	if _, err := repo.CreateShiftAssignment(ctx, bizID, domain.ShiftAssignmentRecord{
		EmployeeID: empB, ShiftID: tpl.ID, Date: "2026-12-09",
	}); err != nil {
		t.Fatalf("create aEmpB: %v", err)
	}
	if err := repo.PublishRosterAssignments(ctx, bizID, "2026-12-09", "2026-12-10"); err != nil {
		t.Fatalf("publish 2026-12-09: %v", err)
	}
	// Unpublished draft on 2026-12-11 for empA must NOT appear.
	if _, err := repo.CreateShiftAssignment(ctx, bizID, domain.ShiftAssignmentRecord{
		EmployeeID: empA, ShiftID: tpl.ID, Date: "2026-12-11",
	}); err != nil {
		t.Fatalf("create unpublished draft: %v", err)
	}
	// Published assignment in another business for same empA ID must NOT appear.
	if _, err := repo.CreateShiftAssignment(ctx, otherBizID, domain.ShiftAssignmentRecord{
		EmployeeID: empA, ShiftID: otherTpl.ID, Date: "2026-12-09",
	}); err != nil {
		t.Fatalf("create otherBiz assignment: %v", err)
	}
	if err := repo.PublishRosterAssignments(ctx, otherBizID, "2026-12-09", "2026-12-10"); err != nil {
		t.Fatalf("publish otherBiz: %v", err)
	}

	gotAssigns, err := repo.ListPublishedEmployeeAssignmentsInRange(ctx, bizID, empA, weekStart, weekEnd)
	if err != nil {
		t.Fatalf("ListPublishedEmployeeAssignmentsInRange: %v", err)
	}
	if len(gotAssigns) != 1 || gotAssigns[0].ID != aPub.ID || gotAssigns[0].Name != "Opening" || gotAssigns[0].StartTime != "07:00:00" {
		t.Fatalf("got assignments %+v, want only published ID=%d Opening", gotAssigns, aPub.ID)
	}
}
