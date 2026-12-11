package api

import (
	"github.com/voxire/onion/internal/modules/hr/hr_leave/internal/domain"
	hrleavev1 "github.com/voxire/voxie/gen/go/hr/leave/v1"
)

func leaveTypeToProto(lt domain.LeaveTypeRecord) *hrleavev1.LeaveTypePayload {
	var accrualRule *string
	var accrualAmount *float64
	var requiresDocAfterDays *int32

	if lt.AccrualRule != "" {
		accrualRule = &lt.AccrualRule
	}
	if lt.AccrualAmount > 0 {
		accrualAmount = &lt.AccrualAmount
	}
	if lt.RequiresDocumentationAfterDays != 0 {
		requiresDocAfterDays = &lt.RequiresDocumentationAfterDays
	}

	return &hrleavev1.LeaveTypePayload{
		Id:                             lt.ID,
		OwnerId:                        lt.OwnerID,
		Name:                           lt.Name,
		IsPaid:                         lt.IsPaid,
		RequiresApproval:               lt.RequiresApproval,
		AccrualRule:                    accrualRule,
		AccrualAmount:                  accrualAmount,
		MaxCarryoverDays:               lt.MaxCarryoverDays,
		MinNoticeDays:                  lt.MinNoticeDays,
		RequiresDocumentationAfterDays: requiresDocAfterDays,
		IsActive:                       lt.IsActive,
		CreatedAt:                      lt.CreatedAt.Unix(),
		UpdatedAt:                      lt.UpdatedAt.Unix(),
	}
}

func leaveRequestToProto(r domain.LeaveRequestRecord) *hrleavev1.LeaveRequestPayload {
	var notes, rejectionReason *string
	if r.Notes != "" {
		notes = &r.Notes
	}
	if r.RejectionReason != "" {
		rejectionReason = &r.RejectionReason
	}

	var employeeName *string
	if r.EmployeeName != "" {
		employeeName = &r.EmployeeName
	}

	return &hrleavev1.LeaveRequestPayload{
		EmployeeName:         employeeName,
		Id:                   r.ID,
		OwnerId:              r.OwnerID,
		EmployeeId:           r.EmployeeID,
		LeaveTypeId:          r.LeaveTypeID,
		StartDate:            r.StartDate,
		EndDate:              r.EndDate,
		TotalDays:            r.TotalDays,
		Notes:                notes,
		Status:               r.Status,
		CurrentApprovalLevel: r.CurrentApprovalLevel,
		RejectionReason:      rejectionReason,
		CreatedAt:            r.CreatedAt.Unix(),
		UpdatedAt:            r.UpdatedAt.Unix(),
	}
}

func leaveBalanceToProto(b domain.LeaveBalanceRecord) *hrleavev1.LeaveBalancePayload {
	remaining := b.EntitledDays - b.UsedDays - b.PendingDays
	var employeeName *string
	if b.EmployeeName != "" {
		employeeName = &b.EmployeeName
	}

	return &hrleavev1.LeaveBalancePayload{
		EmployeeName:  employeeName,
		Id:            b.ID,
		OwnerId:       b.OwnerID,
		EmployeeId:    b.EmployeeID,
		LeaveTypeId:   b.LeaveTypeID,
		Year:          b.Year,
		EntitledDays:  b.EntitledDays,
		UsedDays:      b.UsedDays,
		PendingDays:   b.PendingDays,
		RemainingDays: remaining,
		CreatedAt:     b.CreatedAt.Unix(),
		UpdatedAt:     b.UpdatedAt.Unix(),
	}
}
