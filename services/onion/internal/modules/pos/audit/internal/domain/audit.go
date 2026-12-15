package domain

import (
	"encoding/json"
	"time"
)

type AuditLog struct {
	ID               int64
	BusinessID       int64
	BranchID         int64
	TerminalID       *int64
	SessionID        *int64
	EmployeeID       int64
	EmployeeName     *string
	PosUserID        *int64
	RecordedByUserID *int64
	Action           string
	EntityType       string
	EntityID         *int64
	Details          *json.RawMessage
	Reason           string
	Note             string
	BeforeState      json.RawMessage
	AfterState       json.RawMessage
	CorrectsID       *int64
	IPAddress        *string
	CreatedAt        time.Time
}

type AuditLogInput struct {
	BusinessID       int64
	BranchID         int64
	TerminalID       *int64
	SessionID        *int64
	EmployeeID       int64
	PosUserID        *int64
	RecordedByUserID *int64
	Action           string
	EntityType       string
	EntityID         *int64
	Details          *json.RawMessage
	Reason           string
	Note             string
	BeforeState      json.RawMessage
	AfterState       json.RawMessage
	CorrectsID       *int64
	// HistoryKey makes a retried write land once per business.
	HistoryKey *string
	IPAddress  *string
}

type AuditLogFilter struct {
	BusinessID int64
	// From is the first instant included and To the first instant after the
	// range.
	From       time.Time
	To         time.Time
	BranchID   *int64
	TerminalID *int64
	EmployeeID *int64
	// Group keeps the actions of one kind, such as "register".
	Group           *string
	Action          *string
	EntityType      *string
	Limit           int32
	CursorCreatedAt *time.Time
	CursorID        *int64
}

type AuditLogPage struct {
	Logs       []AuditLog
	NextCursor string
}

// Groups are the kinds of History event a reader can filter by. An action's
// group is the part before its first dot, as in "register.entry.recorded".
var Groups = map[string]bool{
	"order":    true,
	"register": true,
	"cash":     true,
	"customer": true,
	"people":   true,
	"stock":    true,
	"device":   true,
	"print":    true,
}

// Visibility is how much of a location's History a reader may see.
type Visibility string

const (
	// VisibilityOwn is the reader's own lines at one location, last 24 hours.
	VisibilityOwn Visibility = "own"
	// VisibilityLocation is everyone's lines at one location.
	VisibilityLocation Visibility = "location"
	// VisibilityBusiness is every location of the business.
	VisibilityBusiness Visibility = "business"
)
