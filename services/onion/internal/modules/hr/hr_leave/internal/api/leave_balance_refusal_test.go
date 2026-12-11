package api

import (
	"testing"

	"github.com/voxire/onion/internal/modules/hr/hr_leave/internal/domain"
)

func TestLeaveBalanceRefusalNamesTheTypeAndAllowance(t *testing.T) {
	cases := []struct {
		name string
		err  *domain.LeaveBalanceError
		want string
	}{
		{
			name: "not enough days",
			err: &domain.LeaveBalanceError{Cause: domain.ErrInsufficientLeaveBalance, LeaveTypeName: "Annual Leave",
				Year: 2027, EntitledDays: 21, RemainingDays: 2, RequestedDays: 5},
			want: "Not enough Annual Leave in 2027: 2 of 21 days left, 5 requested.",
		},
		{
			name: "half days and an overdrawn balance",
			err: &domain.LeaveBalanceError{Cause: domain.ErrInsufficientLeaveBalance, LeaveTypeName: "Sick Leave",
				Year: 2026, EntitledDays: 10.5, RemainingDays: -1, RequestedDays: 0.5},
			want: "Not enough Sick Leave in 2026: 0 of 10.5 days left, 0.5 requested.",
		},
		{
			name: "no allowance set up",
			err:  &domain.LeaveBalanceError{Cause: domain.ErrLeaveBalanceNotFound, LeaveTypeName: "Annual Leave", Year: 2027},
			want: "No Annual Leave allowance is set up for this employee in 2027.",
		},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			if got := leaveBalanceRefusal(tc.err); got != tc.want {
				t.Fatalf("got %q, want %q", got, tc.want)
			}
		})
	}
}
