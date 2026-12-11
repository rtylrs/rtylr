package notifications

import (
	"context"

	"github.com/voxire/onion/internal/modules/notifications/internal/application"
	"github.com/voxire/onion/internal/modules/notifications/internal/domain"
)

// Subject is one record notifications can be about, such as a Flow task.
type Subject struct {
	BusinessID  int64
	App         string
	SubjectType string
	SubjectID   int64
}

func (s Subject) domain() domain.Subject {
	return domain.Subject{BusinessID: s.BusinessID, App: s.App, SubjectType: s.SubjectType, SubjectID: s.SubjectID}
}

// Why someone follows a record automatically.
const (
	FollowAssignee  = domain.FollowAssignee
	FollowCommenter = domain.FollowCommenter
	FollowMentioned = domain.FollowMentioned
)

// Levels for a container such as a project.
const (
	LevelAll      = domain.LevelAll
	LevelMentions = domain.LevelMentions
	LevelMute     = domain.LevelMute
)

// FollowAuto records that someone follows a record because they took part in
// it. An explicit Follow or Unfollow is never undone.
func (m *Module) FollowAuto(ctx context.Context, subject Subject, userID int64, reason string) error {
	return m.service.FollowAuto(ctx, subject.domain(), userID, reason)
}

// SetFollowing records the person choosing Follow or Unfollow. Callers check
// that the person can see the record.
func (m *Module) SetFollowing(ctx context.Context, subject Subject, userID int64, following bool) error {
	return m.service.SetFollowing(ctx, subject.domain(), userID, following)
}

// Follows maps everyone with a follow row on the record to whether they
// follow it; false is an explicit Unfollow.
func (m *Module) Follows(ctx context.Context, subject Subject) (map[int64]bool, error) {
	return m.service.Follows(ctx, subject.domain())
}

// Following reports the person's own choice, and whether they have one.
func (m *Module) Following(ctx context.Context, subject Subject, userID int64) (following, known bool, err error) {
	return m.service.Following(ctx, subject.domain(), userID)
}

// ScopeLevels maps everyone with a level on one container to it.
func (m *Module) ScopeLevels(ctx context.Context, businessID int64, app, scopeType string, scopeID int64) (map[int64]string, error) {
	return m.service.ScopeLevels(ctx, businessID, app, scopeType, scopeID)
}

// KeywordWatchers maps everyone in the business who set keywords to them.
func (m *Module) KeywordWatchers(ctx context.Context, businessID int64) (map[int64][]string, error) {
	return m.service.KeywordWatchers(ctx, businessID)
}

// SetLevel sets someone's level for a container, such as a project; "default"
// clears it.
func (m *Module) SetLevel(ctx context.Context, businessID, userID int64, app, scopeType string, scopeID int64, level string) error {
	return m.service.SetLevel(ctx, businessID, userID, domain.ScopeLevel{App: app, ScopeType: scopeType, ScopeID: scopeID, Level: level})
}

// SetKeywords replaces someone's keywords.
func (m *Module) SetKeywords(ctx context.Context, businessID, userID int64, keywords []string) error {
	_, err := m.service.SetKeywords(ctx, businessID, userID, keywords)
	return err
}

// SetImportantPeople replaces who someone marked important.
func (m *Module) SetImportantPeople(ctx context.Context, businessID, userID int64, people []int64) error {
	_, err := m.service.SetImportantPeople(ctx, businessID, userID, people)
	return err
}

// Person is someone active in a business.
type Person = application.Person

// PeopleDirectory lists the active people in a business.
type PeopleDirectory = application.PeopleDirectory

// WithPeople lets Settings offer the workspace's people by name when choosing
// important people.
func (m *Module) WithPeople(people PeopleDirectory) *Module {
	m.service.SetPeople(people)
	return m
}
