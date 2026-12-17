package domain

import (
	"errors"
	"strings"
)

// A project's statuses are its board columns. These errors guard the two ways
// a delete could leave a project unusable.
var (
	ErrStatusInUse         = errors.New("status still has tasks; choose a status to move them to")
	ErrLastDoneStatus      = errors.New("a project needs at least one done status")
	ErrStatusMoveTarget    = errors.New("move target must be another status in the same project")
	ErrStatusTemplateDone  = errors.New("the template needs at least one done status")
	ErrStatusTemplateSize  = errors.New("the template needs between 1 and 30 statuses")
	ErrStatusOrderMismatch = errors.New("status order must list every status in the project exactly once")
)

// StatusOrderSpacing is the gap a reorder leaves between positions, so a
// single create can still slot between two neighbours without renumbering.
const StatusOrderSpacing = 10

// ValidateStatusOrder reports whether ids is exactly the current set, each id
// once. A partial list is rejected rather than merged: there is no single
// correct place for the statuses it leaves out.
func ValidateStatusOrder(current []Status, ids []int64) error {
	if len(ids) != len(current) {
		return ErrStatusOrderMismatch
	}
	want := make(map[int64]bool, len(current))
	for _, s := range current {
		want[s.ID] = true
	}
	for _, id := range ids {
		if !want[id] {
			return ErrStatusOrderMismatch
		}
		delete(want, id)
	}
	return nil
}

// StatusTemplateItem is one entry of a business's status template, the set a
// new project copies.
type StatusTemplateItem struct {
	Name         string
	Bucket       string
	LegacyStatus string
	Color        string
	SortOrder    int32
}

// DefaultStatusSet is the template a business has until it saves its own.
func DefaultStatusSet() []StatusTemplateItem {
	return []StatusTemplateItem{
		{Name: "Backlog", Bucket: StatusBucketBacklog, LegacyStatus: TaskStatusBacklog, Color: "#94a3b8", SortOrder: 0},
		{Name: "To Do", Bucket: StatusBucketBacklog, LegacyStatus: TaskStatusTodo, Color: "#9ca3af", SortOrder: 10},
		{Name: "In Progress", Bucket: StatusBucketActive, LegacyStatus: TaskStatusInProgress, Color: "#3b82f6", SortOrder: 20},
		{Name: "In Review", Bucket: StatusBucketActive, LegacyStatus: TaskStatusInReview, Color: "#f59e0b", SortOrder: 30},
		{Name: "Done", Bucket: StatusBucketDone, LegacyStatus: TaskStatusDone, Color: "#22c55e", SortOrder: 900},
		{Name: "Cancelled", Bucket: StatusBucketCancelled, LegacyStatus: TaskStatusCancelled, Color: "#ef4444", SortOrder: 1000},
	}
}

// StatusChange compares a task read before and after a write and returns the
// status names History records, as people see them at that moment. Two statuses
// can share a built-in one, so the status row decides first. A task without a
// row counts as being on the default status for its built-in one.
func StatusChange(before, after Task) (from, to string, changed bool) {
	from, to = shownStatusName(before), shownStatusName(after)
	if statusRowID(before) != statusRowID(after) && from != to {
		return from, to, true
	}
	if before.Status == after.Status {
		return "", "", false
	}
	// A project without a status for the new built-in one keeps the task on the
	// same row, whose name would say nothing about the change.
	return defaultStatusName(before.Status), defaultStatusName(after.Status), true
}

func statusRowID(task Task) int64 {
	if task.StatusID == nil {
		return 0
	}
	return *task.StatusID
}

func shownStatusName(task Task) string {
	if task.StatusName != "" {
		return task.StatusName
	}
	return defaultStatusName(task.Status)
}

func defaultStatusName(legacyStatus string) string {
	for _, item := range DefaultStatusSet() {
		if item.LegacyStatus == legacyStatus {
			return item.Name
		}
	}
	return legacyStatus
}

// NormalizeStatusTemplate validates a template before it replaces the stored
// one. Positions are rewritten to the submitted order so the template never
// carries gaps or ties.
func NormalizeStatusTemplate(items []StatusTemplateItem) ([]StatusTemplateItem, error) {
	if len(items) == 0 || len(items) > 30 {
		return nil, ErrStatusTemplateSize
	}
	seen := make(map[string]bool, len(items))
	out := make([]StatusTemplateItem, 0, len(items))
	hasDone := false
	for i, item := range items {
		in, err := NormalizeStatusInput(StatusInput{
			Name: item.Name, Bucket: item.Bucket, LegacyStatus: item.LegacyStatus, Color: item.Color,
		})
		if err != nil {
			return nil, err
		}
		key := strings.ToLower(in.Name)
		if seen[key] {
			return nil, ErrStatusNameTaken
		}
		seen[key] = true
		if in.Bucket == StatusBucketDone {
			hasDone = true
		}
		out = append(out, StatusTemplateItem{
			Name: in.Name, Bucket: in.Bucket, LegacyStatus: in.LegacyStatus, Color: in.Color,
			SortOrder: int32(i * 10), // #nosec G115 -- bounded by the 30-entry limit above.
		})
	}
	if !hasDone {
		return nil, ErrStatusTemplateDone
	}
	return out, nil
}
