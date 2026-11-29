package application

import (
	"context"
	"fmt"
	"sort"
	"strings"

	"github.com/voxire/onion/internal/modules/notifications/internal/domain"
)

type targetingStore interface {
	FollowAuto(ctx context.Context, s domain.Subject, userID int64, reason string) error
	SetFollowing(ctx context.Context, s domain.Subject, userID int64, following bool) error
	Follows(ctx context.Context, s domain.Subject) (map[int64]bool, error)
	Following(ctx context.Context, s domain.Subject, userID int64) (following, known bool, err error)
	SetLevel(ctx context.Context, businessID, userID int64, level domain.ScopeLevel) error
	CountLevels(ctx context.Context, businessID, userID int64) (int64, error)
	ScopeLevels(ctx context.Context, businessID int64, app, scopeType string, scopeID int64) (map[int64]string, error)
	UserLevels(ctx context.Context, businessID, userID int64) ([]domain.ScopeLevel, error)
	Keywords(ctx context.Context, businessID, userID int64) ([]string, error)
	ReplaceKeywords(ctx context.Context, businessID, userID int64, keywords []string) error
	BusinessKeywords(ctx context.Context, businessID int64) (map[int64][]string, error)
	ImportantPeople(ctx context.Context, businessID, userID int64) ([]int64, error)
	ReplaceImportantPeople(ctx context.Context, businessID, userID int64, people []int64) error
	IsImportantPerson(ctx context.Context, businessID, userID, personID int64) (bool, error)
}

func (s *Service) targeting() (targetingStore, error) {
	store, ok := s.repo.(targetingStore)
	if !ok {
		return nil, ErrNotConfigured
	}
	return store, nil
}

func invalid(format string, args ...any) error {
	return fmt.Errorf("%w: "+format, append([]any{ErrInvalidPreference}, args...)...)
}

// FollowAuto records that someone follows a record because they took part in
// it: assigned, commented or mentioned. An explicit choice is never undone.
func (s *Service) FollowAuto(ctx context.Context, subject domain.Subject, userID int64, reason string) error {
	store, err := s.targeting()
	if err != nil {
		return err
	}
	if !subject.Valid() || userID <= 0 || !domain.ValidFollowReason(reason) {
		return invalid("record, person and reason are required")
	}
	return store.FollowAuto(ctx, subject, userID, reason)
}

// SetFollowing is the person choosing Follow or Unfollow. The app checks they
// can see the record first.
func (s *Service) SetFollowing(ctx context.Context, subject domain.Subject, userID int64, following bool) error {
	store, err := s.targeting()
	if err != nil {
		return err
	}
	if !subject.Valid() || userID <= 0 {
		return invalid("record and person are required")
	}
	return store.SetFollowing(ctx, subject, userID, following)
}

// Follows maps everyone with a follow row on the record to whether they
// follow it; false is an explicit Unfollow.
func (s *Service) Follows(ctx context.Context, subject domain.Subject) (map[int64]bool, error) {
	store, err := s.targeting()
	if err != nil {
		return nil, err
	}
	if !subject.Valid() {
		return nil, invalid("record is required")
	}
	return store.Follows(ctx, subject)
}

// Following reports the person's own choice, and whether there is one.
func (s *Service) Following(ctx context.Context, subject domain.Subject, userID int64) (following, known bool, err error) {
	store, err := s.targeting()
	if err != nil {
		return false, false, err
	}
	if !subject.Valid() || userID <= 0 {
		return false, false, invalid("record and person are required")
	}
	return store.Following(ctx, subject, userID)
}

// SetLevel stores the person's level for a container such as a project.
func (s *Service) SetLevel(ctx context.Context, businessID, userID int64, level domain.ScopeLevel) error {
	store, err := s.targeting()
	if err != nil {
		return err
	}
	if businessID <= 0 || userID <= 0 || level.App == "" || len(level.App) > 32 ||
		level.ScopeType == "" || len(level.ScopeType) > 32 || level.ScopeID <= 0 {
		return invalid("app and container are required")
	}
	if !domain.ValidLevel(level.Level) {
		return invalid("level must be all, default, mentions or mute")
	}
	if level.Level != domain.LevelDefault {
		count, err := store.CountLevels(ctx, businessID, userID)
		if err != nil {
			return err
		}
		if count >= domain.MaxLevels {
			current, err := store.ScopeLevels(ctx, businessID, level.App, level.ScopeType, level.ScopeID)
			if err != nil {
				return err
			}
			if _, has := current[userID]; !has {
				return invalid("at most %d levels", domain.MaxLevels)
			}
		}
	}
	return store.SetLevel(ctx, businessID, userID, level)
}

// Levels lists the person's levels in the business.
func (s *Service) Levels(ctx context.Context, businessID, userID int64) ([]domain.ScopeLevel, error) {
	store, err := s.targeting()
	if err != nil {
		return nil, err
	}
	return store.UserLevels(ctx, businessID, userID)
}

// ScopeLevels maps everyone with a level on one container to it.
func (s *Service) ScopeLevels(ctx context.Context, businessID int64, app, scopeType string, scopeID int64) (map[int64]string, error) {
	store, err := s.targeting()
	if err != nil {
		return nil, err
	}
	if businessID <= 0 || app == "" || scopeType == "" || scopeID <= 0 {
		return nil, invalid("container is required")
	}
	return store.ScopeLevels(ctx, businessID, app, scopeType, scopeID)
}

// Keywords lists the person's keywords.
func (s *Service) Keywords(ctx context.Context, businessID, userID int64) ([]string, error) {
	store, err := s.targeting()
	if err != nil {
		return nil, err
	}
	return store.Keywords(ctx, businessID, userID)
}

// SetKeywords replaces the person's keywords. Spaces are folded, repeats
// that differ only in case are dropped, and each must be 2 to 60 characters.
func (s *Service) SetKeywords(ctx context.Context, businessID, userID int64, raw []string) ([]string, error) {
	store, err := s.targeting()
	if err != nil {
		return nil, err
	}
	seen := map[string]bool{}
	keywords := make([]string, 0, len(raw))
	for _, r := range raw {
		keyword, ok := domain.NormalizeKeyword(r)
		if !ok {
			return nil, invalid("each keyword must be %d to %d characters", domain.MinKeywordLength, domain.MaxKeywordLength)
		}
		folded := strings.ToLower(keyword)
		if seen[folded] {
			continue
		}
		seen[folded] = true
		keywords = append(keywords, keyword)
	}
	if len(keywords) > domain.MaxKeywords {
		return nil, invalid("at most %d keywords", domain.MaxKeywords)
	}
	sort.Strings(keywords)
	if err := store.ReplaceKeywords(ctx, businessID, userID, keywords); err != nil {
		return nil, err
	}
	return keywords, nil
}

// KeywordWatchers maps everyone in the business who set keywords to them.
func (s *Service) KeywordWatchers(ctx context.Context, businessID int64) (map[int64][]string, error) {
	store, err := s.targeting()
	if err != nil {
		return nil, err
	}
	if businessID <= 0 {
		return nil, invalid("business is required")
	}
	return store.BusinessKeywords(ctx, businessID)
}

// ImportantPeople lists who the person marked important.
func (s *Service) ImportantPeople(ctx context.Context, businessID, userID int64) ([]int64, error) {
	store, err := s.targeting()
	if err != nil {
		return nil, err
	}
	return store.ImportantPeople(ctx, businessID, userID)
}

// SetImportantPeople replaces the list. Each must be someone in the business
// other than the person themself.
func (s *Service) SetImportantPeople(ctx context.Context, businessID, userID int64, people []int64) ([]int64, error) {
	store, err := s.targeting()
	if err != nil {
		return nil, err
	}
	if s.members == nil {
		return nil, ErrNotConfigured
	}
	seen := map[int64]bool{}
	clean := make([]int64, 0, len(people))
	for _, person := range people {
		if person <= 0 || person == userID {
			return nil, invalid("choose other people in this workspace")
		}
		if seen[person] {
			continue
		}
		seen[person] = true
		clean = append(clean, person)
	}
	if len(clean) > domain.MaxImportantPeople {
		return nil, invalid("at most %d important people", domain.MaxImportantPeople)
	}
	for _, person := range clean {
		member, err := s.members.IsBusinessUser(ctx, businessID, person)
		if err != nil {
			return nil, err
		}
		if !member {
			return nil, invalid("choose people in this workspace")
		}
	}
	sort.Slice(clean, func(i, j int) bool { return clean[i] < clean[j] })
	if err := store.ReplaceImportantPeople(ctx, businessID, userID, clean); err != nil {
		return nil, err
	}
	return clean, nil
}

// Person is someone in the business, for choosing important people.
type Person struct {
	ID   int64
	Name string
}

// PeopleDirectory lists the active people in a business.
type PeopleDirectory func(ctx context.Context, businessID int64) ([]Person, error)

// SetPeople lets the settings page offer the workspace's people by name.
func (s *Service) SetPeople(people PeopleDirectory) { s.people = people }

// maxChoices bounds how many people the settings page offers.
const maxChoices = 500

// ImportantPeopleChoices lists who the person can mark important: everyone
// active in the business but them, by name.
func (s *Service) ImportantPeopleChoices(ctx context.Context, businessID, userID int64) ([]Person, error) {
	if s.people == nil {
		return []Person{}, nil
	}
	all, err := s.people(ctx, businessID)
	if err != nil {
		return nil, err
	}
	out := make([]Person, 0, len(all))
	for _, p := range all {
		if p.ID != userID && p.ID > 0 && strings.TrimSpace(p.Name) != "" {
			out = append(out, p)
		}
	}
	sort.SliceStable(out, func(i, j int) bool { return strings.ToLower(out[i].Name) < strings.ToLower(out[j].Name) })
	if len(out) > maxChoices {
		out = out[:maxChoices]
	}
	return out, nil
}

// breaksThrough reports whether an event reaches the recipient through quiet
// hours and a pause: an assignment or mention from someone they marked
// important.
func (s *Service) breaksThrough(ctx context.Context, event domain.Event, recipient int64) (bool, error) {
	if event.ActorID <= 0 || !domain.Direct(event.EventType) {
		return false, nil
	}
	store, ok := s.repo.(targetingStore)
	if !ok {
		return false, nil
	}
	return store.IsImportantPerson(ctx, event.BusinessID, recipient, event.ActorID)
}

// splitBreakthrough separates rows that skip quiet hours and a pause.
func splitBreakthrough(rows []domain.EmailRow) (held, through []domain.EmailRow) {
	for _, row := range rows {
		if row.Breakthrough {
			through = append(through, row)
		} else {
			held = append(held, row)
		}
	}
	return held, through
}
