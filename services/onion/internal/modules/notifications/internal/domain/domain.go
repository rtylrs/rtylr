package domain

import "time"

type Notification struct {
	ID         int64
	OwnerID    int64
	BusinessID int64
	UserID     int64
	App        string
	EventType  string
	Title      string
	Body       string
	Type       string
	ActorID    int64
	// ActorName is filled when listing, from the business's member names.
	ActorName    string
	SubjectType  string
	SubjectID    int64
	SubjectTitle string
	ContextLabel string
	ContextColor string
	DedupeKey    string
	IsRead       bool
	NeedsAction  bool
	// ResolvedAt is when a needs-action row was handled; nil while it is open.
	ResolvedAt *time.Time
	// SnoozedUntil hides the row from lists until then.
	SnoozedUntil *time.Time
	// ShowInApp is false when the person turned this event off in the app but
	// still wants it by email; the row then exists only to be emailed.
	ShowInApp bool
	// EmailWanted marks a row for email; EmailDueAt is when an instant email
	// may go out, and nil for the daily summary.
	EmailWanted bool
	EmailDueAt  *time.Time
	// PushWanted marks a row for a push to the person's devices, due at
	// PushDueAt.
	PushWanted bool
	PushDueAt  *time.Time
	// Breakthrough rows come from someone the reader marked important; their
	// email and push skip quiet hours and a pause.
	Breakthrough bool
	Link         string
	CreatedAt    time.Time
}

// Event is something that happened in an app that some people should hear
// about. The app names the candidate recipients; the engine drops the actor
// and anyone who is no longer active in the business.
type Event struct {
	BusinessID   int64
	App          string
	EventType    string
	Type         string
	ActorID      int64
	SubjectType  string
	SubjectID    int64
	SubjectTitle string
	ContextLabel string
	ContextColor string
	Title        string
	Body         string
	Link         string
	// DedupeKey makes the event safe to retry: one row per recipient per key.
	DedupeKey string
	// NeedsAction puts the row under "Needs you" until it is resolved.
	NeedsAction bool
	Recipients  []int64
}

// Resolution settles the open needs-action rows about one record, after the
// app saw the work done. UserID 0 means every recipient; an empty EventType
// means every event type.
type Resolution struct {
	BusinessID  int64
	App         string
	SubjectType string
	SubjectID   int64
	UserID      int64
	EventType   string
}
