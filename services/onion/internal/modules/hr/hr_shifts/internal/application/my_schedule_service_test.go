package application

import (
	"context"
	"errors"
	"testing"

	"github.com/voxire/onion/internal/modules/hr/hr_shifts/internal/domain"
)

func TestGetMySchedule_CombinesShiftsAndPublishedAssignmentsSorted(t *testing.T) {
	repo := &mockRepo{
		staffShifts: []domain.ShiftRecord{
			{ID: 11, StaffID: 10, Date: "2026-12-09", StartTime: "14:00:00", EndTime: "22:00:00", Status: "scheduled", Color: "#22C55E"},
			{ID: 12, StaffID: 10, Date: "2026-12-09", StartTime: "08:00:00", EndTime: "12:00:00", Status: "cancelled"},
		},
		pubAssigns: []domain.MyScheduleShift{
			{ID: 21, Source: "assignment", Date: "2026-12-08", StartTime: "09:00:00", EndTime: "17:00:00", Status: "scheduled", Name: "Morning", Color: "#3B82F6", Published: true},
			{ID: 22, Source: "assignment", Date: "2026-12-10", StartTime: "10:00:00", EndTime: "18:00:00", Status: "cancelled", Published: true},
		},
	}
	svc := NewService(
		context.Background(),
		repo,
		nil,
		&mockPermissions{employeeID: 42},
		&mockStaffResolver{staffByUser: 10},
	)

	ws, shifts, err := svc.GetMySchedule(context.Background(), 1001, 501, "2026-12-07")
	if err != nil {
		t.Fatalf("GetMySchedule: %v", err)
	}
	if ws != "2026-12-07" {
		t.Fatalf("weekStart = %q, want 2026-12-07", ws)
	}
	if len(shifts) != 2 {
		t.Fatalf("got %d shifts, want 2 (cancelled excluded): %+v", len(shifts), shifts)
	}
	if shifts[0].ID != 21 || shifts[0].Source != "assignment" || shifts[0].StartTime != "09:00" || shifts[0].EndTime != "17:00" {
		t.Fatalf("unexpected first shift: %+v", shifts[0])
	}
	if shifts[1].ID != 11 || shifts[1].Source != "shift" || shifts[1].StartTime != "14:00" || shifts[1].EndTime != "22:00" {
		t.Fatalf("unexpected second shift: %+v", shifts[1])
	}
}

func TestGetMySchedule_FallsBackToEmployeeLinkedStaffID(t *testing.T) {
	repo := &mockRepo{
		staffShifts: []domain.ShiftRecord{
			{ID: 31, StaffID: 10, Date: "2026-12-08", StartTime: "09:00:00", EndTime: "17:00:00", Status: "scheduled"},
		},
	}
	svc := NewService(
		context.Background(),
		repo,
		nil,
		&mockPermissions{employeeID: 42},
		&mockStaffResolver{userErr: domain.ErrStaffNotLinked, staffByEmployee: 10},
	)

	_, shifts, err := svc.GetMySchedule(context.Background(), 1001, 501, "2026-12-07")
	if err != nil {
		t.Fatalf("GetMySchedule: %v", err)
	}
	if len(shifts) != 1 || shifts[0].ID != 31 {
		t.Fatalf("expected shift 31 via employee fallback, got %+v", shifts)
	}
}

func TestGetMySchedule_UnlinkedUserGetsEmptyList(t *testing.T) {
	repo := &mockRepo{
		staffShifts: []domain.ShiftRecord{{ID: 99, StaffID: 88, Date: "2026-12-08"}},
		pubAssigns:  []domain.MyScheduleShift{{ID: 98, Date: "2026-12-08"}},
	}
	svc := NewService(
		context.Background(),
		repo,
		nil,
		&mockPermissions{employeeID: 0},
		&mockStaffResolver{userErr: domain.ErrStaffNotLinked, employeeErr: domain.ErrStaffNotLinked},
	)

	_, shifts, err := svc.GetMySchedule(context.Background(), 1001, 501, "2026-12-07")
	if err != nil {
		t.Fatalf("GetMySchedule: %v", err)
	}
	if len(shifts) != 0 {
		t.Fatalf("expected 0 shifts for unlinked user, got %+v", shifts)
	}
}

func TestGetMySchedule_RejectsInvalidDate(t *testing.T) {
	svc := NewService(context.Background(), &mockRepo{}, nil, nil, nil)
	_, _, err := svc.GetMySchedule(context.Background(), 1001, 501, "not-a-date")
	if !errors.Is(err, domain.ErrInvalidScheduleDate) {
		t.Fatalf("expected ErrInvalidScheduleDate, got %v", err)
	}
}
