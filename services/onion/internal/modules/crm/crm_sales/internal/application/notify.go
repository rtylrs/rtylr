package application

import (
	"context"

	"github.com/voxire/onion/internal/modules/crm/crm_sales/internal/domain"
	"github.com/voxire/onion/internal/platform/logger"
)

// maxBulkAssignNotices bounds the notices one bulk assignment sends, so a
// thousand-lead reassignment stays a quick request.
const maxBulkAssignNotices = 200

// SetNotifier lets assignments and deal moves reach the people they concern.
// Without one, sales works as before and tells nobody.
func (s *Service) SetNotifier(notifier domain.SalesNotifier) { s.notifier = notifier }

func assignee(id *int64) int64 {
	if id == nil {
		return 0
	}
	return *id
}

// handOver clears the assignment waiting on whoever had the record and tells
// the new assignee, unless they gave it to themselves.
func (s *Service) handOver(ctx context.Context, businessID, actorID int64, subject string, id int64, title, context string, previous, next int64) {
	if s.notifier == nil || previous == next {
		return
	}
	if previous > 0 {
		s.resolve(ctx, businessID, subject, id, previous)
	}
	if next <= 0 || next == actorID {
		return
	}
	s.notify(ctx, domain.SalesNotice{
		BusinessID:  businessID,
		ActorID:     actorID,
		Subject:     subject,
		Event:       domain.NoticeAssigned,
		ID:          id,
		Title:       title,
		Context:     context,
		NeedsAction: true,
		Recipients:  []int64{next},
	})
}

// announceDealMove tells the deal's owner someone else moved it, and clears
// the assignment once the deal is won or lost.
func (s *Service) announceDealMove(ctx context.Context, businessID, actorID int64, deal domain.Deal, stage domain.Stage) {
	if s.notifier == nil {
		return
	}
	if stage.Kind != domain.StageOpen {
		s.resolve(ctx, businessID, domain.NoticeDeal, deal.ID, 0)
	}
	owner := assignee(deal.AssignedTo)
	if owner <= 0 || owner == actorID {
		return
	}
	s.notify(ctx, domain.SalesNotice{
		BusinessID: businessID,
		ActorID:    actorID,
		Subject:    domain.NoticeDeal,
		Event:      domain.NoticeStageChanged,
		ID:         deal.ID,
		Title:      deal.Title,
		Context:    s.pipelineName(ctx, businessID, deal.PipelineID),
		Detail:     stage.Name,
		Recipients: []int64{owner},
	})
}

func (s *Service) pipelineName(ctx context.Context, businessID, pipelineID int64) string {
	pipeline, err := s.repo.GetPipeline(ctx, businessID, pipelineID)
	if err != nil {
		return ""
	}
	return pipeline.Name
}

// leadAssignees reads who has each lead before a bulk change, so only real
// handovers are announced. A failed read announces nothing.
func (s *Service) leadAssignees(ctx context.Context, businessID int64, ids []int64) []domain.LeadRef {
	if s.notifier == nil {
		return nil
	}
	refs, err := s.repo.LeadRefs(ctx, businessID, ids)
	if err != nil {
		logger.Ctx(ctx).Error("crm sales: failed to read lead owners", logger.Any("business_id", businessID), logger.Error(err))
		return nil
	}
	return refs
}

func (s *Service) resolve(ctx context.Context, businessID int64, subject string, id, userID int64) {
	if err := s.notifier.Resolve(ctx, businessID, subject, id, userID); err != nil {
		logger.Ctx(ctx).Error("crm sales: failed to clear an assignment", logger.String("subject", subject), logger.Any("id", id), logger.Error(err))
	}
}

// notify never fails the sales change it reports.
func (s *Service) notify(ctx context.Context, notice domain.SalesNotice) {
	if err := s.notifier.Notify(ctx, notice); err != nil {
		logger.Ctx(ctx).Error("crm sales: failed to notify", logger.String("event", notice.Event), logger.Any("id", notice.ID), logger.Error(err))
	}
}
