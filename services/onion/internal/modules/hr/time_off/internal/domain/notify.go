package domain

import "context"

// Time-off notification events. They are the leave events, so one setting
// covers both pages.
const (
	TimeOffRequested = "requested"
	TimeOffApproved  = "approved"
	TimeOffRejected  = "rejected"
)

// TimeOffRef is what a notification says about a request, and the account
// of the staff member it is for (zero when they have none).
type TimeOffRef struct {
	ID          int64
	Type        string
	StartDate   string
	EndDate     string
	Reason      string
	StaffUserID int64
}

// TimeOffNotice is one thing to tell people about a time-off request.
type TimeOffNotice struct {
	BusinessID int64
	Event      string
	RequestID  int64
	ActorID    int64
	// Type is the request's kind as shown, e.g. Vacation.
	Type      string
	StartDate string
	EndDate   string
	// Reason is why it was asked for, or why it was declined.
	Reason      string
	NeedsAction bool
	Recipients  []int64
}

// TimeOffNotifier delivers time-off notices, clears a request's approvals
// once it is decided, and lists who can decide one.
type TimeOffNotifier interface {
	Notify(ctx context.Context, notice TimeOffNotice) error
	Resolve(ctx context.Context, businessID, requestID int64) error
	Approvers(ctx context.Context, businessID int64) ([]int64, error)
}
