package domain

import "context"

// What a sales notification is about.
const (
	NoticeLead = "lead"
	NoticeDeal = "deal"
)

// Sales notification events.
const (
	NoticeAssigned     = "assigned"
	NoticeStageChanged = "stage_changed"
	// NoticeImported sums up the leads one import gave a rep; its ID is the
	// import, its Title the file and its Detail how many leads.
	NoticeImported = "imported"
	// NoticeCaptured is a lead that arrived from outside with nobody on it
	// yet; its Detail is where it came from.
	NoticeCaptured = "captured"
)

// SalesNotice is one thing to tell people about a lead or a deal.
type SalesNotice struct {
	BusinessID int64
	ActorID    int64
	// Subject is NoticeLead or NoticeDeal.
	Subject string
	Event   string
	ID      int64
	Title   string
	// Context is the deal's pipeline.
	Context string
	// Detail is the stage a deal moved to.
	Detail      string
	NeedsAction bool
	Recipients  []int64
}

// SalesNotifier delivers sales notices and clears an assignment waiting on
// someone once the lead or deal moves on. A zero userID clears everything
// waiting on the lead or deal, for everyone. Managers are the people who can
// give a lead to someone.
type SalesNotifier interface {
	Notify(ctx context.Context, notice SalesNotice) error
	Resolve(ctx context.Context, businessID int64, subject string, id, userID int64) error
	Managers(ctx context.Context, businessID int64) ([]int64, error)
}

// RepLeadCount is how many of an import's leads went to one rep.
type RepLeadCount struct {
	RepID int64
	Leads int
}

// LeadRef is a lead's name and who has it, for notifications.
type LeadRef struct {
	ID         int64
	Name       string
	AssignedTo *int64
}
