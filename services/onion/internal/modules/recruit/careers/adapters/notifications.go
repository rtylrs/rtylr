// Package careersadapters connects Recruit applications to the shared notifications module.
package careersadapters

import (
	"context"
	"fmt"
	"strings"

	"github.com/voxire/onion/internal/modules/notifications"
	"github.com/voxire/onion/internal/modules/recruit/careers"
	"github.com/voxire/onion/internal/platform/authorization"
)

const (
	recruitApp             = "recruit"
	applicationSubjectType = "recruit_submission"
	applicationEventType   = "recruit.application.received"
	viewCandidatesPerm     = "recruit:candidates:view"
)

type applicationNotifier struct {
	module *notifications.Module
}

// NewApplicationNotifier delivers new-application notices to business members
// who hold recruit:candidates:view.
func NewApplicationNotifier(module *notifications.Module) careers.ApplicationNotifier {
	return applicationNotifier{module: module}
}

func (a applicationNotifier) Notify(ctx context.Context, n careers.ApplicationNotice) error {
	if a.module == nil || n.BusinessID <= 0 || n.SubmissionID <= 0 {
		return nil
	}
	recipients, err := a.module.PeopleWithPermission(ctx, n.BusinessID, authorization.AppRecruit, viewCandidatesPerm)
	if err != nil || len(recipients) == 0 {
		return err
	}
	opening := strings.TrimSpace(n.CareerTitle)
	if opening == "" {
		opening = "Open role"
	}
	candidate := strings.TrimSpace(n.CandidateName)
	if candidate == "" {
		candidate = "Candidate"
	}
	_, err = a.module.Notify(ctx, notifications.Event{
		BusinessID:   n.BusinessID,
		App:          recruitApp,
		EventType:    applicationEventType,
		SubjectType:  applicationSubjectType,
		SubjectID:    n.SubmissionID,
		SubjectTitle: opening,
		Title:        "New application for " + opening + ": " + candidate,
		Body:         candidate,
		Link:         fmt.Sprintf("/recruit/submissions?submission=%d", n.SubmissionID),
		DedupeKey:    fmt.Sprintf("recruit-submission:%d", n.SubmissionID),
		NeedsAction:  true,
		Recipients:   recipients,
	})
	return err
}

func (a applicationNotifier) Resolve(ctx context.Context, businessID, submissionID int64) error {
	if a.module == nil || businessID <= 0 || submissionID <= 0 {
		return nil
	}
	return a.module.ResolveSubject(ctx, notifications.Resolution{
		BusinessID:  businessID,
		App:         recruitApp,
		SubjectType: applicationSubjectType,
		SubjectID:   submissionID,
	})
}
