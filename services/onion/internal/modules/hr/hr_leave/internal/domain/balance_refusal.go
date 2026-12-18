package domain

import "fmt"

// LeaveBalanceError explains why a request was refused for lack of balance:
// which leave type, which year, and how many days were left against how many
// were asked for. It wraps ErrInsufficientLeaveBalance or
// ErrLeaveBalanceNotFound, so errors.Is keeps working for every caller.
type LeaveBalanceError struct {
	Cause         error
	LeaveTypeName string
	Year          int32
	EntitledDays  float64
	RemainingDays float64
	RequestedDays float64
}

func (e *LeaveBalanceError) Error() string {
	return fmt.Sprintf("%v: %s %d", e.Cause, e.LeaveTypeName, e.Year)
}

func (e *LeaveBalanceError) Unwrap() error { return e.Cause }

// FutureYearSeed asks the request transaction to create an employee's missing
// balances for a year after the current one and grant each leave type's
// yearly allowance, so a refused request leaves no rows behind.
type FutureYearSeed struct {
	Year int32
	// Allowances maps a leave type id to the days granted for the whole year.
	Allowances map[int64]float64
}

// YearlyAllowance is the number of days a leave type grants over a full year,
// and false when the type does not accrue.
func YearlyAllowance(lt LeaveTypeRecord) (float64, bool) {
	if lt.AccrualAmount <= 0 {
		return 0, false
	}
	switch lt.AccrualRule {
	case AccrualRuleAnnual:
		return lt.AccrualAmount, true
	case AccrualRuleMonthly:
		return 12 * lt.AccrualAmount, true
	default:
		return 0, false
	}
}
