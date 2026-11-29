package domain

import "time"

type Notification struct {
	ID           int64
	OwnerID      int64
	BusinessID   int64
	UserID       int64
	App          string
	EventType    string
	Title        string
	Body         string
	Type         string
	ActorID      int64
	SubjectType  string
	SubjectID    int64
	SubjectTitle string
	ContextLabel string
	ContextColor string
	DedupeKey    string
	IsRead       bool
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
	DedupeKey  string
	Recipients []int64
}
