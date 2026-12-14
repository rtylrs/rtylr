package domain

import "context"

// ApplicationNotice carries only non-sensitive metadata for a new application
// notification. Candidate contact details and CV links are deliberately omitted.
type ApplicationNotice struct {
	BusinessID    int64
	SubmissionID  int64
	CareerTitle   string
	CandidateName string
}

// ApplicationNotifier alerts recruiters when a new application arrives and
// resolves pending notices once the application is triaged.
type ApplicationNotifier interface {
	Notify(ctx context.Context, notice ApplicationNotice) error
	Resolve(ctx context.Context, businessID, submissionID int64) error
}
