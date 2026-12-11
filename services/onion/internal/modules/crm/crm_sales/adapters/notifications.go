// Package salesadapters connects CRM sales to the shared notifications module.
package salesadapters

import (
	"context"
	"fmt"

	crmsales "github.com/voxire/onion/internal/modules/crm/crm_sales"
	"github.com/voxire/onion/internal/modules/notifications"
	"github.com/voxire/onion/internal/platform/authorization"
)

const (
	crmApp = "crm"
	// importSubjectType is one import's leads, summed up for one rep.
	importSubjectType = "crm_lead_import"
	// managePermission is what it takes to give a lead to someone.
	managePermission = "crm:customers:edit"
)

var subjectTypes = map[string]string{
	crmsales.NoticeLead: "crm_lead",
	crmsales.NoticeDeal: "crm_deal",
}

// The stored titles are the English fallback; the Portal and emails write the
// sentence in the reader's language from the event type.
var titles = map[string]string{
	crmsales.NoticeLead + "." + crmsales.NoticeAssigned:     "Lead assigned to you",
	crmsales.NoticeDeal + "." + crmsales.NoticeAssigned:     "Deal assigned to you",
	crmsales.NoticeDeal + "." + crmsales.NoticeStageChanged: "Deal moved",
	crmsales.NoticeLead + "." + crmsales.NoticeImported:     "Leads imported for you",
	crmsales.NoticeLead + "." + crmsales.NoticeCaptured:     "New lead to assign",
}

type salesNotifier struct{ module *notifications.Module }

// NewSalesNotifier sends lead and deal notices through the shared
// notifications.
func NewSalesNotifier(module *notifications.Module) crmsales.SalesNotifier {
	return salesNotifier{module: module}
}

func (a salesNotifier) Notify(ctx context.Context, n crmsales.SalesNotice) error {
	subjectType, ok := subjectTypes[n.Subject]
	title, known := titles[n.Subject+"."+n.Event]
	if !ok || !known || n.ID <= 0 {
		return nil
	}
	// Only people who can open the CRM are told; the rest could not act on it.
	recipients, err := a.module.KeepWithPermission(ctx, n.BusinessID, authorization.AppCRM, "", n.Recipients)
	if err != nil || len(recipients) == 0 {
		return err
	}
	event := notifications.Event{
		BusinessID:   n.BusinessID,
		App:          crmApp,
		EventType:    "crm." + n.Subject + "." + n.Event,
		ActorID:      n.ActorID,
		SubjectType:  subjectType,
		SubjectID:    n.ID,
		SubjectTitle: n.Title,
		ContextLabel: n.Context,
		Title:        title,
		Body:         n.Detail,
		Link:         fmt.Sprintf("/crm/sales/%ss/%d", n.Subject, n.ID),
		NeedsAction:  n.NeedsAction,
		Recipients:   recipients,
	}
	if n.Event == crmsales.NoticeImported {
		// The summary is about the import and opens the rep's leads from it.
		event.SubjectType = importSubjectType
		event.Link = fmt.Sprintf("/crm/sales/leads?import=%d", n.ID)
		event.DedupeKey = fmt.Sprintf("crm-import:%d", n.ID)
	}
	_, err = a.module.Notify(ctx, event)
	return err
}

// Managers are the people who can give a lead to someone.
func (a salesNotifier) Managers(ctx context.Context, businessID int64) ([]int64, error) {
	return a.module.PeopleWithPermission(ctx, businessID, authorization.AppCRM, managePermission)
}

func (a salesNotifier) Resolve(ctx context.Context, businessID int64, subject string, id, userID int64) error {
	subjectType, ok := subjectTypes[subject]
	if !ok {
		return nil
	}
	res := notifications.Resolution{
		BusinessID:  businessID,
		App:         crmApp,
		SubjectType: subjectType,
		SubjectID:   id,
		UserID:      userID,
	}
	if userID > 0 {
		// One person's assignment; for everyone, anything still waiting on it.
		res.EventType = "crm." + subject + "." + crmsales.NoticeAssigned
	}
	return a.module.ResolveSubject(ctx, res)
}
