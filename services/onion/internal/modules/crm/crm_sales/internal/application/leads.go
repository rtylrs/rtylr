package application

import (
	"context"

	"github.com/voxire/onion/internal/modules/crm/crm_sales/internal/domain"
)

// ListLeads returns one page of leads. day is the caller's calendar day, which
// follow-up windows and date bounds are relative to.
func (s *Service) ListLeads(ctx context.Context, businessID int64, f domain.LeadFilter, day domain.CallerDay) (domain.LeadPage, error) {
	if err := f.Normalize(); err != nil {
		return domain.LeadPage{}, err
	}
	f.Limit = pageSize(f.Limit)
	return s.repo.ListLeads(ctx, businessID, f, day)
}

// LeadStats summarises the leads a filter selects, counting every status.
func (s *Service) LeadStats(ctx context.Context, businessID int64, f domain.LeadFilter, day domain.CallerDay) (domain.LeadStats, error) {
	f.Statuses = nil
	if err := f.Normalize(); err != nil {
		return domain.LeadStats{}, err
	}
	return s.repo.LeadStats(ctx, businessID, f, day)
}

// LeadFacets lists the values leads have, for the filter pickers.
func (s *Service) LeadFacets(ctx context.Context, businessID int64) (domain.LeadFacets, error) {
	return s.repo.LeadFacets(ctx, businessID)
}

func (s *Service) GetLead(ctx context.Context, businessID, id int64) (domain.Lead, error) {
	return s.repo.GetLead(ctx, businessID, id)
}

func (s *Service) CreateLead(ctx context.Context, businessID, actorID int64, in domain.LeadInput) (domain.Lead, error) {
	if err := in.Normalize(); err != nil {
		return domain.Lead{}, err
	}
	if err := s.validateAssignee(ctx, businessID, in.AssignedTo); err != nil {
		return domain.Lead{}, err
	}
	lead, err := s.repo.CreateLead(ctx, businessID, actorID, in)
	if err != nil {
		return domain.Lead{}, err
	}
	s.handOver(ctx, businessID, actorID, domain.NoticeLead, lead.ID, lead.DisplayName(), "", 0, assignee(lead.AssignedTo))
	return lead, nil
}

// UpdateLead applies a full edit; the status rules are checked against the
// stored status. actorID is who made the edit, for the assignee's notice.
func (s *Service) UpdateLead(ctx context.Context, businessID, actorID, id int64, changes domain.LeadChanges) (domain.Lead, error) {
	if err := s.validateAssignee(ctx, businessID, changes.AssignedTo); err != nil {
		return domain.Lead{}, err
	}
	var previous int64
	if s.notifier != nil {
		if before, err := s.repo.GetLead(ctx, businessID, id); err == nil {
			previous = assignee(before.AssignedTo)
		}
	}
	lead, err := s.repo.UpdateLead(ctx, businessID, id, changes)
	if err != nil {
		return domain.Lead{}, err
	}
	s.taken(ctx, businessID, lead.ID, previous, assignee(lead.AssignedTo))
	s.handOver(ctx, businessID, actorID, domain.NoticeLead, lead.ID, lead.DisplayName(), "", previous, assignee(lead.AssignedTo))
	if s.notifier != nil && !lead.Status.IsWorking() {
		// A lead no longer being worked asks nothing more of anyone.
		s.resolve(ctx, businessID, domain.NoticeLead, lead.ID, 0)
	}
	return lead, nil
}

func (s *Service) DeleteLead(ctx context.Context, businessID, id int64) error {
	if err := s.repo.DeleteLead(ctx, businessID, id); err != nil {
		return err
	}
	if s.notifier != nil {
		s.resolve(ctx, businessID, domain.NoticeLead, id, 0)
	}
	return nil
}

// UpdateLeads assigns or re-statuses many leads and reports how many changed.
// actorID is who made the change, for the new assignee's notices.
func (s *Service) UpdateLeads(ctx context.Context, businessID, actorID int64, update domain.BulkLeadUpdate) (int64, error) {
	if err := update.Normalize(); err != nil {
		return 0, err
	}
	if update.Unassign {
		update.AssignTo = nil
	} else if err := s.validateAssignee(ctx, businessID, update.AssignTo); err != nil {
		return 0, err
	}
	var before []domain.LeadRef
	if update.Status == "" {
		before = s.leadAssignees(ctx, businessID, update.IDs)
	}
	updated, err := s.repo.UpdateLeads(ctx, businessID, update)
	if err != nil {
		return 0, err
	}
	if s.notifier == nil {
		return updated, nil
	}
	if update.Status != "" {
		if !update.Status.IsWorking() {
			for _, id := range update.IDs {
				s.resolve(ctx, businessID, domain.NoticeLead, id, 0)
			}
		}
		return updated, nil
	}
	sent := 0
	for _, lead := range before {
		previous, next := assignee(lead.AssignedTo), assignee(update.AssignTo)
		if previous == next {
			continue
		}
		s.taken(ctx, businessID, lead.ID, previous, next)
		if sent == maxBulkAssignNotices {
			// The rest are still cleared for whoever had them.
			next = 0
		} else if next > 0 && next != actorID {
			sent++
		}
		s.handOver(ctx, businessID, actorID, domain.NoticeLead, lead.ID, lead.Name, "", previous, next)
	}
	return updated, nil
}

// DeleteLeads removes the unconverted leads among ids and reports how many.
func (s *Service) DeleteLeads(ctx context.Context, businessID int64, ids []int64) (int64, error) {
	if len(ids) == 0 || len(ids) > 1000 {
		return 0, &domain.ValidationError{Message: "delete between 1 and 1000 leads at a time"}
	}
	deleted, err := s.repo.DeleteLeads(ctx, businessID, ids)
	if err != nil || s.notifier == nil {
		return deleted, err
	}
	// Converted leads stay, and their notices were already cleared.
	for _, id := range ids {
		s.resolve(ctx, businessID, domain.NoticeLead, id, 0)
	}
	return deleted, nil
}

// ConvertLead qualifies a lead. With a deal, it opens in the chosen pipeline
// stage (by default the default pipeline's first open stage) and inherits the
// lead's estimated value, owner and name.
func (s *Service) ConvertLead(ctx context.Context, businessID, actorID, id int64, in domain.ConvertLeadInput) (domain.Lead, *domain.Deal, error) {
	lead, err := s.repo.GetLead(ctx, businessID, id)
	if err != nil {
		return domain.Lead{}, nil, err
	}
	if lead.Status == domain.LeadQualified {
		return domain.Lead{}, nil, domain.ErrLeadConverted
	}
	if !in.CreateDeal {
		converted, _, err := s.repo.ConvertLead(ctx, businessID, actorID, id, nil, nil, s.now())
		if err != nil {
			return domain.Lead{}, nil, err
		}
		s.announceConversion(ctx, businessID, actorID, converted, nil)
		return converted, nil, nil
	}
	deal := in.Deal
	if deal.Title == "" {
		deal.Title = lead.DisplayName()
	}
	if deal.Value == 0 && lead.Value != nil {
		deal.Value = *lead.Value
		if deal.Billing == "" {
			deal.Billing = lead.Billing
		}
	}
	if err := deal.Normalize(); err != nil {
		return domain.Lead{}, nil, err
	}
	if err := s.validateAssignee(ctx, businessID, deal.AssignedTo); err != nil {
		return domain.Lead{}, nil, err
	}
	stage, err := s.openStage(ctx, businessID, deal.PipelineID, deal.StageID)
	if err != nil {
		return domain.Lead{}, nil, err
	}
	converted, opened, err := s.repo.ConvertLead(ctx, businessID, actorID, id, &deal, &stage, s.now())
	if err != nil {
		return domain.Lead{}, nil, err
	}
	s.announceConversion(ctx, businessID, actorID, converted, opened)
	return converted, opened, nil
}

// announceConversion clears the lead's assignment, which is done, and tells
// whoever the new deal went to.
func (s *Service) announceConversion(ctx context.Context, businessID, actorID int64, lead domain.Lead, deal *domain.Deal) {
	if s.notifier == nil {
		return
	}
	s.resolve(ctx, businessID, domain.NoticeLead, lead.ID, 0)
	if deal != nil {
		s.handOver(ctx, businessID, actorID, domain.NoticeDeal, deal.ID, deal.Title, s.pipelineName(ctx, businessID, deal.PipelineID), 0, assignee(deal.AssignedTo))
	}
}

// LinkLeadCustomer records the customer a converted lead's person became.
func (s *Service) LinkLeadCustomer(ctx context.Context, businessID, leadID, customerID int64) error {
	if err := s.repo.LinkLeadCustomer(ctx, businessID, leadID, customerID); err != nil {
		return err
	}
	s.invalidate(ctx, businessID)
	return nil
}
