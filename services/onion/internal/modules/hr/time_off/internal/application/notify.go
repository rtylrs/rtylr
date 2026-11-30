package application

import (
	"context"
	"strings"

	"github.com/voxire/onion/internal/modules/hr/time_off/internal/domain"
	"github.com/voxire/onion/internal/platform/logger"
)

// SetNotifier lets requests reach the people who can approve them and
// decisions reach the person off. Without one, time off tells nobody.
func (s *Service) SetNotifier(notifier domain.TimeOffNotifier) { s.notifier = notifier }

// askApprovers tells everyone who can approve time off about a new request,
// except the person it is for and whoever filed it.
func (s *Service) askApprovers(ctx context.Context, businessID, filedBy, requestID int64) {
	if s.notifier == nil {
		return
	}
	ref, ok := s.noticeRef(ctx, businessID, requestID)
	if !ok {
		return
	}
	approvers, err := s.notifier.Approvers(ctx, businessID)
	if err != nil {
		logger.Ctx(ctx).Error("time off: failed to find approvers", logger.Any("business_id", businessID), logger.Error(err))
		return
	}
	recipients := make([]int64, 0, len(approvers))
	for _, id := range approvers {
		if id > 0 && id != ref.StaffUserID && id != filedBy {
			recipients = append(recipients, id)
		}
	}
	if len(recipients) == 0 {
		return
	}
	// The request reads as the staff member's own, even when a manager filed it.
	actor := ref.StaffUserID
	if actor <= 0 {
		actor = filedBy
	}
	s.notify(ctx, notice(businessID, domain.TimeOffRequested, actor, ref, ref.Reason, true, recipients))
}

// announceDecision clears the request's approvals and tells the person off.
func (s *Service) announceDecision(ctx context.Context, businessID int64, input domain.TimeOffApprovalInput) {
	if s.notifier == nil {
		return
	}
	if err := s.notifier.Resolve(ctx, businessID, input.ID); err != nil {
		logger.Ctx(ctx).Error("time off: failed to clear approvals", logger.Any("request_id", input.ID), logger.Error(err))
	}
	ref, ok := s.noticeRef(ctx, businessID, input.ID)
	if !ok || ref.StaffUserID <= 0 || ref.StaffUserID == input.ApprovedBy {
		return
	}
	event, reason := domain.TimeOffApproved, ""
	if input.Status == "rejected" {
		event, reason = domain.TimeOffRejected, input.Notes
	}
	s.notify(ctx, notice(businessID, event, input.ApprovedBy, ref, reason, false, []int64{ref.StaffUserID}))
}

func (s *Service) noticeRef(ctx context.Context, businessID, requestID int64) (domain.TimeOffRef, bool) {
	ref, err := s.repo.TimeOffNoticeRef(ctx, businessID, requestID)
	if err != nil {
		logger.Ctx(ctx).Error("time off: failed to read the request", logger.Any("request_id", requestID), logger.Error(err))
		return domain.TimeOffRef{}, false
	}
	return ref, true
}

func notice(businessID int64, event string, actor int64, ref domain.TimeOffRef, reason string, needsAction bool, recipients []int64) domain.TimeOffNotice {
	return domain.TimeOffNotice{
		BusinessID:  businessID,
		Event:       event,
		RequestID:   ref.ID,
		ActorID:     actor,
		Type:        TypeLabel(ref.Type),
		StartDate:   ref.StartDate,
		EndDate:     ref.EndDate,
		Reason:      strings.TrimSpace(reason),
		NeedsAction: needsAction,
		Recipients:  recipients,
	}
}

// notify never fails the request it reports.
func (s *Service) notify(ctx context.Context, n domain.TimeOffNotice) {
	if err := s.notifier.Notify(ctx, n); err != nil {
		logger.Ctx(ctx).Error("time off: failed to notify", logger.String("event", n.Event), logger.Any("request_id", n.RequestID), logger.Error(err))
	}
}
