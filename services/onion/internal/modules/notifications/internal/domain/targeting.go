package domain

import "strings"

// Levels a person can choose for a container such as a project. No level
// means their normal settings apply.
const (
	// LevelAll: hear about every record in it, as if following each one.
	LevelAll = "all"
	// LevelMentions: only mentions (direct, group and keyword) and assignments.
	LevelMentions = "mentions"
	// LevelMute: only assignments to them.
	LevelMute = "mute"
	// LevelDefault clears a level.
	LevelDefault = "default"
)

// ValidLevel reports whether a level can be stored or cleared.
func ValidLevel(level string) bool {
	switch level {
	case LevelAll, LevelMentions, LevelMute, LevelDefault:
		return true
	}
	return false
}

// Limits on what one person keeps per business.
const (
	MaxKeywords        = 20
	MaxKeywordLength   = 60
	MinKeywordLength   = 2
	MaxImportantPeople = 20
	MaxLevels          = 500
)

// Follow reasons. A manual choice always wins over an automatic one.
const (
	FollowManual    = "manual"
	FollowAssignee  = "assignee"
	FollowCommenter = "commenter"
	FollowMentioned = "mentioned"
)

// ValidFollowReason reports whether an automatic follow reason is known.
func ValidFollowReason(reason string) bool {
	switch reason {
	case FollowAssignee, FollowCommenter, FollowMentioned:
		return true
	}
	return false
}

// Subject is one record notifications can be about.
type Subject struct {
	BusinessID  int64
	App         string
	SubjectType string
	SubjectID   int64
}

// Valid reports whether the subject names a real record.
func (s Subject) Valid() bool {
	return s.BusinessID > 0 && s.App != "" && len(s.App) <= 32 &&
		s.SubjectType != "" && len(s.SubjectType) <= 32 && s.SubjectID > 0
}

// ScopeLevel is a person's level for one container.
type ScopeLevel struct {
	App       string
	ScopeType string
	ScopeID   int64
	Level     string
}

// Direct reports whether an event is addressed to the reader personally: an
// assignment or a mention. Only these break through quiet hours and a pause
// when they come from an important person.
func Direct(eventType string) bool {
	kind := eventType[strings.LastIndex(eventType, ".")+1:]
	return kind == "assigned" || kind == "mentioned"
}

// NormalizeKeyword trims a keyword and folds its spaces. It reports false for
// one that is too short or too long.
func NormalizeKeyword(raw string) (string, bool) {
	keyword := strings.Join(strings.Fields(raw), " ")
	n := len([]rune(keyword))
	if n < MinKeywordLength || n > MaxKeywordLength {
		return "", false
	}
	return keyword, true
}
