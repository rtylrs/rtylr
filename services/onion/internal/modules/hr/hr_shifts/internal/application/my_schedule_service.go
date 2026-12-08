package application

import (
	"context"
	"errors"
	"sort"
	"strings"
	"time"

	"github.com/voxire/onion/internal/modules/hr/hr_shifts/internal/domain"
)

func trimHHMM(t string) string {
	if len(t) >= 5 && t[2] == ':' {
		return t[:5]
	}
	return t
}

func mondayOfWeek(t time.Time) time.Time {
	d := time.Date(t.Year(), t.Month(), t.Day(), 0, 0, 0, 0, time.UTC)
	weekday := int(d.Weekday())
	if weekday == 0 {
		weekday = 7
	}
	return d.AddDate(0, 0, -(weekday - 1))
}

func (s *Service) resolveCallerStaffID(ctx context.Context, businessID, callerUserID, callerEmployeeID int64) (int64, error) {
	if s.staffResolver == nil || businessID <= 0 {
		return 0, nil
	}
	if callerUserID > 0 {
		staffID, err := s.staffResolver.StaffIDByUserID(ctx, businessID, callerUserID)
		if err == nil && staffID > 0 {
			return staffID, nil
		}
		if err != nil && !errors.Is(err, domain.ErrStaffNotLinked) {
			return 0, err
		}
	}
	if callerEmployeeID > 0 {
		staffID, err := s.staffResolver.StaffIDByEmployeeID(ctx, businessID, callerEmployeeID)
		if err == nil && staffID > 0 {
			return staffID, nil
		}
		if err != nil && !errors.Is(err, domain.ErrStaffNotLinked) {
			return 0, err
		}
	}
	return 0, nil
}

// GetMySchedule returns only the signed-in user's own shifts for the 7-day
// window starting at weekStart (defaulting to Monday of the current week). It
// combines attendance shifts in hr_shifts with published roster assignments in
// hr_shift_assignments and never reads another employee's schedule.
func (s *Service) GetMySchedule(ctx context.Context, businessID, callerUserID int64, weekStartStr string) (string, []domain.MyScheduleShift, error) {
	var start time.Time
	trimmed := strings.TrimSpace(weekStartStr)
	if trimmed == "" {
		start = mondayOfWeek(time.Now().UTC())
	} else {
		parsed, err := time.Parse(time.DateOnly, trimmed)
		if err != nil {
			return "", nil, domain.ErrInvalidScheduleDate
		}
		start = parsed
	}
	weekStart := start.Format(time.DateOnly)
	weekEnd := start.AddDate(0, 0, 7).Format(time.DateOnly)

	callerEmpID := s.resolveCallerEmployeeID(ctx, businessID, callerUserID)
	callerStaffID, err := s.resolveCallerStaffID(ctx, businessID, callerUserID, callerEmpID)
	if err != nil {
		return weekStart, nil, err
	}

	result := make([]domain.MyScheduleShift, 0)

	if callerStaffID > 0 {
		shifts, err := s.repo.ListStaffShiftsInRange(ctx, businessID, callerStaffID, weekStart, weekEnd)
		if err != nil {
			return weekStart, nil, err
		}
		for _, sh := range shifts {
			if sh.Status == "cancelled" {
				continue
			}
			result = append(result, domain.MyScheduleShift{
				ID:        sh.ID,
				Source:    "shift",
				Date:      sh.Date,
				StartTime: trimHHMM(sh.StartTime),
				EndTime:   trimHHMM(sh.EndTime),
				Status:    sh.Status,
				Name:      sh.Name,
				Color:     sh.Color,
				Notes:     sh.Notes,
				Published: true,
			})
		}
	}

	if callerEmpID > 0 {
		assignments, err := s.repo.ListPublishedEmployeeAssignmentsInRange(ctx, businessID, callerEmpID, weekStart, weekEnd)
		if err != nil {
			return weekStart, nil, err
		}
		for _, a := range assignments {
			if a.Status == "cancelled" {
				continue
			}
			a.StartTime = trimHHMM(a.StartTime)
			a.EndTime = trimHHMM(a.EndTime)
			result = append(result, a)
		}
	}

	sort.Slice(result, func(i, j int) bool {
		if result[i].Date != result[j].Date {
			return result[i].Date < result[j].Date
		}
		if result[i].StartTime != result[j].StartTime {
			return result[i].StartTime < result[j].StartTime
		}
		return result[i].ID < result[j].ID
	})

	return weekStart, result, nil
}
