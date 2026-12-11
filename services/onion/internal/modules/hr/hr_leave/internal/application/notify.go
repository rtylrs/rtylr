package application

import (
	"context"

	"github.com/voxire/onion/internal/modules/hr/hr_leave/internal/domain"
	"github.com/voxire/onion/internal/platform/logger"
)

// maxLeaveApproverScan bounds how many employees one request checks when
// looking for the people who can decide it.
const maxLeaveApproverScan = 500

// SetNotifier lets leave requests reach their approvers and the people who
// asked. Without one, leave works as before and tells nobody.
func (s *Service) SetNotifier(notifier domain.LeaveNotifier) { s.notifier = notifier }

// SetEmployees finds the accounts behind employees for notifications.
func (s *Service) SetEmployees(employees domain.EmployeeDirectory) { s.employees = employees }

// leaveApprovers is everyone who could decide the request at its current
// step, found with the same checks a decision runs: the approval permission,
// and the approval chain's approver or role for this step when the type needs
// approval. The person on leave never approves their own.
func (s *Service) leaveApprovers(ctx context.Context, ownerID int64, req domain.LeaveRequestRecord, lt *domain.LeaveTypeRecord) []int64 {
	if s.employees == nil || s.permissions == nil || lt == nil {
		return nil
	}
	var levels []domain.ApprovalLevelInfo
	if lt.RequiresApproval {
		if s.approvalProvider == nil {
			return nil
		}
		chain, err := s.approvalProvider.GetApprovalChain(ctx, ownerID, "leave")
		if err != nil || chain == nil {
			// Nobody can approve until a chain is set up, so nobody is asked.
			return nil
		}
		levels = chain.Levels
	}
	employees, err := s.employees.ActiveEmployees(ctx, ownerID)
	if err != nil {
		logger.Ctx(ctx).Error("leave: failed to list approvers", logger.Any("business_id", ownerID), logger.Error(err))
		return nil
	}
	if len(employees) > maxLeaveApproverScan {
		employees = employees[:maxLeaveApproverScan]
	}
	approvers := make([]int64, 0)
	for _, e := range employees {
		if e.ID == req.EmployeeID || e.UserID <= 0 {
			continue
		}
		allowed, err := s.permissions.HasPermission(ctx, ownerID, e.ID, permissionApproveTimeOff)
		if err != nil || !allowed {
			continue
		}
		matched, err := s.approverMatchesChain(ctx, ownerID, e.ID, req.CurrentApprovalLevel, levels)
		if err != nil || !matched {
			continue
		}
		approvers = append(approvers, e.UserID)
	}
	return approvers
}

// employeeUser is the account of the person a request is for, or 0.
func (s *Service) employeeUser(ctx context.Context, ownerID, employeeID int64) int64 {
	if s.employees == nil {
		return 0
	}
	userID, err := s.employees.EmployeeUserID(ctx, ownerID, employeeID)
	if err != nil {
		return 0
	}
	return userID
}

func (s *Service) leaveTypeName(ctx context.Context, ownerID, leaveTypeID int64) string {
	lt, err := s.repo.GetLeaveType(ctx, ownerID, leaveTypeID)
	if err != nil || lt == nil {
		return ""
	}
	return lt.Name
}

// askApprovers tells the people who can decide the request at its current
// step that it waits for them. The person on leave is named as the one
// asking, even when someone filed it for them.
func (s *Service) askApprovers(ctx context.Context, ownerID, callerUserID int64, req domain.LeaveRequestRecord, lt *domain.LeaveTypeRecord) {
	if s.notifier == nil || lt == nil {
		return
	}
	approvers := s.leaveApprovers(ctx, ownerID, req, lt)
	recipients := make([]int64, 0, len(approvers))
	for _, id := range approvers {
		if id != callerUserID {
			recipients = append(recipients, id)
		}
	}
	if len(recipients) == 0 {
		return
	}
	actor := s.employeeUser(ctx, ownerID, req.EmployeeID)
	if actor <= 0 {
		actor = callerUserID
	}
	s.notify(ctx, domain.LeaveNotice{
		BusinessID:  ownerID,
		Event:       domain.LeaveRequested,
		ActorID:     actor,
		RequestID:   req.ID,
		LeaveType:   lt.Name,
		StartDate:   req.StartDate,
		EndDate:     req.EndDate,
		NeedsAction: true,
		Recipients:  recipients,
	})
}

// announceDecision clears the approvals waiting on the request and tells the
// person on leave how it went.
func (s *Service) announceDecision(ctx context.Context, ownerID, approverUserID int64, req domain.LeaveRequestRecord, event, reason string) {
	if s.notifier == nil {
		return
	}
	s.resolve(ctx, ownerID, req.ID)
	employee := s.employeeUser(ctx, ownerID, req.EmployeeID)
	if employee <= 0 || employee == approverUserID {
		return
	}
	s.notify(ctx, domain.LeaveNotice{
		BusinessID: ownerID,
		Event:      event,
		ActorID:    approverUserID,
		RequestID:  req.ID,
		LeaveType:  s.leaveTypeName(ctx, ownerID, req.LeaveTypeID),
		StartDate:  req.StartDate,
		EndDate:    req.EndDate,
		Reason:     reason,
		Recipients: []int64{employee},
	})
}

func (s *Service) resolve(ctx context.Context, ownerID, requestID int64) {
	if s.notifier == nil {
		return
	}
	if err := s.notifier.Resolve(ctx, ownerID, requestID); err != nil {
		logger.Ctx(ctx).Error("leave: failed to clear approvals", logger.Any("request_id", requestID), logger.Error(err))
	}
}

// notify never fails the leave change it reports: the request is saved, and
// a missed notification is logged rather than undoing it.
func (s *Service) notify(ctx context.Context, notice domain.LeaveNotice) {
	if err := s.notifier.Notify(ctx, notice); err != nil {
		logger.Ctx(ctx).Error("leave: failed to notify", logger.String("event", notice.Event), logger.Any("request_id", notice.RequestID), logger.Error(err))
	}
}
