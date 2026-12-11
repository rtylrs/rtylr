package application

import (
	"context"
	"sort"
	"strings"
	"unicode"
	"unicode/utf8"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/platform/logger"
)

// Targeting is who hears about a task beyond its assignee: followers,
// per-project levels, keywords and groups. The shared notification store
// keeps the choices; Flow decides who can see the task.
type Targeting interface {
	FollowTask(ctx context.Context, businessID, userID, taskID int64, reason string) error
	SetFollowingTask(ctx context.Context, businessID, userID, taskID int64, following bool) error
	// TaskFollows maps everyone with a follow row on the task to whether they
	// follow it; false is an explicit Unfollow.
	TaskFollows(ctx context.Context, businessID, taskID int64) (map[int64]bool, error)
	// ProjectLevels maps people to their level on the project: all, mentions or mute.
	ProjectLevels(ctx context.Context, businessID, projectID int64) (map[int64]string, error)
	// KeywordWatchers maps people in the business to their keywords.
	KeywordWatchers(ctx context.Context, businessID int64) (map[int64][]string, error)
	// GroupMembers maps each group in the business, by name, to its members.
	GroupMembers(ctx context.Context, businessID int64) (map[string][]int64, error)
}

// SetTargeting turns on following, project levels, keywords and group
// mentions. Without it only the assignee hears about a task, as before.
func (s *Service) SetTargeting(t Targeting) {
	if t != nil {
		s.targeting = t
	}
}

// Automatic follow reasons, matching the shared store's.
const (
	followAssignee  = "assignee"
	followCommenter = "commenter"
	followMentioned = "mentioned"
)

// Project levels, matching the shared store's.
const (
	levelAll      = "all"
	levelMentions = "mentions"
	levelMute     = "mute"
)

// What a notification is, as far as a project level goes.
const (
	reachAssigned = "assigned"
	reachMention  = "mention"
	reachFollow   = "follow"
)

// levelAllows reports whether someone at this project level hears this kind
// of notification. Mute keeps assignments only; Mentions keeps mentions,
// group mentions and keywords too.
func levelAllows(level, reach string) bool {
	switch level {
	case levelMute:
		return reach == reachAssigned
	case levelMentions:
		return reach == reachAssigned || reach == reachMention
	}
	return true
}

// taskAudience is who follows a task, and everyone's level on its project.
type taskAudience struct {
	followers []int64
	levels    map[int64]string
}

func (a taskAudience) level(userID int64) string { return a.levels[userID] }

// audienceFor works out who follows a task: its assignee and reporter, anyone
// who followed it or took part in it, and anyone following the whole project,
// minus anyone who chose Unfollow and anyone who can no longer see it.
func (s *Service) audienceFor(ctx context.Context, task domain.Task) taskAudience {
	assignee := assigneeID(task.AssigneeID)
	audience := taskAudience{levels: map[int64]string{}}
	if s.targeting == nil {
		if assignee != 0 {
			audience.followers = []int64{assignee}
		}
		return audience
	}
	follows, err := s.targeting.TaskFollows(ctx, task.BusinessID, task.ID)
	if err != nil {
		logger.Ctx(ctx).Error("audienceFor: failed to read followers", logger.Int("task_id", int(task.ID)), logger.Error(err))
		follows = map[int64]bool{}
	}
	if task.ProjectID > 0 {
		levels, err := s.targeting.ProjectLevels(ctx, task.BusinessID, task.ProjectID)
		if err != nil {
			logger.Ctx(ctx).Error("audienceFor: failed to read project levels", logger.Int("task_id", int(task.ID)), logger.Error(err))
		} else {
			audience.levels = levels
		}
	}

	seen := map[int64]bool{}
	add := func(userID int64) {
		if userID <= 0 || seen[userID] {
			return
		}
		seen[userID] = true
		if following, known := follows[userID]; known && !following {
			return
		}
		// The assignee can always see their task; anyone else is checked.
		if userID != assignee && !s.CanReadTask(ctx, userID, task.BusinessID, task.ID) {
			return
		}
		audience.followers = append(audience.followers, userID)
	}
	add(assignee)
	add(task.ReporterID)
	for _, userID := range sortedKeys(follows) {
		if follows[userID] {
			add(userID)
		}
	}
	for _, userID := range sortedKeys(audience.levels) {
		if audience.levels[userID] == levelAll {
			add(userID)
		}
	}
	return audience
}

func sortedKeys[V any](m map[int64]V) []int64 {
	keys := make([]int64, 0, len(m))
	for k := range m {
		keys = append(keys, k)
	}
	sort.Slice(keys, func(i, j int) bool { return keys[i] < keys[j] })
	return keys
}

// follow records an automatic follow; a failure only means fewer updates later.
func (s *Service) follow(ctx context.Context, task domain.Task, userID int64, reason string) {
	if s.targeting == nil || userID <= 0 || task.ID <= 0 {
		return
	}
	if err := s.targeting.FollowTask(ctx, task.BusinessID, userID, task.ID, reason); err != nil {
		logger.Ctx(ctx).Error("follow: failed to record a follower",
			logger.Int("task_id", int(task.ID)), logger.Int("user_id", int(userID)), logger.Error(err))
	}
}

// groupMentioned returns who a comment reaches through @project or
// @<group name>, limited to people who can see the task.
func (s *Service) groupMentioned(ctx context.Context, task domain.Task, content string) []int64 {
	if s.targeting == nil || !strings.Contains(content, "@") {
		return nil
	}
	lowered := strings.ToLower(content)
	candidates := map[int64]bool{}
	if task.ProjectID > 0 && containsNameMention(lowered, "project") {
		members, _, err := s.repo.ListProjectMembers(ctx, task.ProjectID, mentionProjectMemberLimit, 0)
		if err != nil {
			logger.Ctx(ctx).Error("groupMentioned: failed to list project members", logger.Int("task_id", int(task.ID)), logger.Error(err))
		}
		for _, member := range members {
			candidates[member.UserID] = true
		}
	}
	groups, err := s.targeting.GroupMembers(ctx, task.BusinessID)
	if err != nil {
		logger.Ctx(ctx).Error("groupMentioned: failed to list groups", logger.Int("task_id", int(task.ID)), logger.Error(err))
	}
	for name, members := range groups {
		if containsNameMention(lowered, strings.ToLower(name)) {
			for _, userID := range members {
				candidates[userID] = true
			}
		}
	}
	out := make([]int64, 0, len(candidates))
	for _, userID := range sortedKeys(candidates) {
		if s.CanReadTask(ctx, userID, task.BusinessID, task.ID) {
			out = append(out, userID)
		}
	}
	return out
}

// keywordHit is someone whose keyword appears in a text.
type keywordHit struct {
	userID  int64
	keyword string
}

// keywordHits finds who set a keyword that appears in the text as a whole
// word or phrase, among people who can see the task, leaving out the actor.
func (s *Service) keywordHits(ctx context.Context, task domain.Task, actorID int64, text string) []keywordHit {
	if s.targeting == nil || strings.TrimSpace(text) == "" {
		return nil
	}
	watchers, err := s.targeting.KeywordWatchers(ctx, task.BusinessID)
	if err != nil {
		logger.Ctx(ctx).Error("keywordHits: failed to read keywords", logger.Int("task_id", int(task.ID)), logger.Error(err))
		return nil
	}
	lowered := strings.ToLower(text)
	out := make([]keywordHit, 0)
	for _, userID := range sortedKeys(watchers) {
		if userID == actorID {
			continue
		}
		for _, keyword := range watchers[userID] {
			if containsWord(lowered, strings.ToLower(keyword)) {
				if s.CanReadTask(ctx, userID, task.BusinessID, task.ID) {
					out = append(out, keywordHit{userID: userID, keyword: keyword})
				}
				break
			}
		}
	}
	return out
}

// containsWord reports whether text holds word as a whole word or phrase, not
// as part of a longer word: "plan" is in "the plan." but not in "planning".
func containsWord(text, word string) bool {
	if word == "" {
		return false
	}
	for offset := 0; offset < len(text); {
		index := strings.Index(text[offset:], word)
		if index < 0 {
			return false
		}
		start := offset + index
		end := start + len(word)
		prev, _ := utf8.DecodeLastRuneInString(text[:start])
		next, _ := utf8.DecodeRuneInString(text[end:])
		before := start == 0 || !(unicode.IsLetter(prev) || unicode.IsDigit(prev))
		after := end == len(text) || !(unicode.IsLetter(next) || unicode.IsDigit(next))
		if before && after {
			return true
		}
		offset = start + 1
	}
	return false
}

// notifyKeywords tells people whose keyword appears in the text, unless they
// already heard about it from this same change.
func (s *Service) notifyKeywords(ctx context.Context, task domain.Task, actorID int64, text string, audience taskAudience, sent map[int64]bool) {
	for _, hit := range s.keywordHits(ctx, task, actorID, text) {
		if sent[hit.userID] || !levelAllows(audience.level(hit.userID), reachMention) {
			continue
		}
		if s.notifyTaskRecipient(ctx, task, hit.userID, actorID, keywordNotification, "", hit.keyword, text) {
			sent[hit.userID] = true
		}
	}
}

// notifyFollowers sends one kind of update to everyone following the task,
// apart from the actor and anyone already told.
func (s *Service) notifyFollowers(
	ctx context.Context,
	task domain.Task,
	actorID int64,
	audience taskAudience,
	sent map[int64]bool,
	notificationType, title, description string,
) {
	for _, userID := range audience.followers {
		if userID == actorID || sent[userID] || !levelAllows(audience.level(userID), reachFollow) {
			continue
		}
		if s.notifyTaskRecipient(ctx, task, userID, actorID, notificationType, "", title, description) {
			sent[userID] = true
		}
	}
}

// FollowState is whether someone follows a task, and how many do.
type FollowState struct {
	Following bool
	Followers int
}

// TaskFollowState reports whether the caller follows the task, counting the
// assignee and reporter, who follow it unless they chose otherwise.
func (s *Service) TaskFollowState(ctx context.Context, businessID, userID, taskID int64) (FollowState, error) {
	if s.targeting == nil {
		return FollowState{}, errNotificationStoreMissing
	}
	task, err := s.repo.GetTaskByID(ctx, taskID)
	if err != nil {
		return FollowState{}, err
	}
	if task.BusinessID != businessID || !s.CanReadTask(ctx, userID, businessID, taskID) {
		return FollowState{}, domain.ErrUnauthorized
	}
	audience := s.audienceFor(ctx, task)
	state := FollowState{Followers: len(audience.followers)}
	for _, follower := range audience.followers {
		if follower == userID {
			state.Following = true
		}
	}
	return state, nil
}

// SetTaskFollowing is the caller choosing Follow or Unfollow on a task they
// can see.
func (s *Service) SetTaskFollowing(ctx context.Context, businessID, userID, taskID int64, following bool) (FollowState, error) {
	if s.targeting == nil {
		return FollowState{}, errNotificationStoreMissing
	}
	task, err := s.repo.GetTaskByID(ctx, taskID)
	if err != nil {
		return FollowState{}, err
	}
	if task.BusinessID != businessID || !s.CanReadTask(ctx, userID, businessID, taskID) {
		return FollowState{}, domain.ErrUnauthorized
	}
	if err := s.targeting.SetFollowingTask(ctx, businessID, userID, taskID, following); err != nil {
		return FollowState{}, err
	}
	return s.TaskFollowState(ctx, businessID, userID, taskID)
}

// memberName is someone's display name in the business, through the same
// identity read the inbox uses for actors; empty when unknown.
func (s *Service) memberName(ctx context.Context, businessID, userID int64) string {
	rows := []domain.Notification{{ActorID: &userID}}
	if err := s.repo.FillNotificationActors(ctx, businessID, rows); err != nil {
		logger.Ctx(ctx).Error("memberName: failed to read a name", logger.Int("user_id", int(userID)), logger.Error(err))
		return ""
	}
	return rows[0].ActorName
}

// announceReassignment tells followers who has the task now, and makes the
// new assignee a follower so they keep hearing about it after it moves on.
func (s *Service) announceReassignment(ctx context.Context, change assigneeChange) {
	if s.targeting == nil || change.next == 0 || change.next == change.previous {
		return
	}
	task, err := s.repo.GetTaskByID(ctx, change.taskID)
	if err != nil {
		logger.Ctx(ctx).Error("announceReassignment: failed to read the task", logger.Int("task_id", int(change.taskID)), logger.Error(err))
		return
	}
	s.follow(ctx, task, change.next, followAssignee)
	// A new task's first assignee is news to the assignee alone.
	if change.previous == 0 {
		return
	}
	name := s.memberName(ctx, task.BusinessID, change.next)
	if name == "" {
		return
	}
	sent := map[int64]bool{change.next: true}
	s.notifyFollowers(ctx, task, change.actorID, s.audienceFor(ctx, task), sent,
		reassignedNotification, reassignedNotificationTitle, name)
}

// announceDueChange tells followers about a new or removed due date. value is
// the new day as 2006-01-02, or empty when the date was removed.
func (s *Service) announceDueChange(ctx context.Context, task domain.Task, actorID int64, value string) {
	if s.targeting == nil {
		return
	}
	s.notifyFollowers(ctx, task, actorID, s.audienceFor(ctx, task), map[int64]bool{},
		dueChangedNotification, dueChangedNotificationTitle, value)
}

// announceTitleKeywords tells people whose keyword is in a new or renamed
// task's title.
func (s *Service) announceTitleKeywords(ctx context.Context, task domain.Task, actorID int64) {
	if s.targeting == nil {
		return
	}
	sent := map[int64]bool{assigneeID(task.AssigneeID): true}
	s.notifyKeywords(ctx, task, actorID, task.Title, s.audienceFor(ctx, task), sent)
}

// MentionGroup is a group a comment can @mention, and how many people who can
// see the task it would reach.
type MentionGroup struct {
	Name   string
	People int
}

// maxMentionGroups bounds the groups offered in the comment box.
const maxMentionGroups = 50

// MentionGroups lists the groups a comment on the task can @mention, for the
// comment box. Groups that would reach nobody who can see the task are left
// out.
func (s *Service) MentionGroups(ctx context.Context, businessID, userID, taskID int64) ([]MentionGroup, error) {
	if s.targeting == nil {
		return []MentionGroup{}, nil
	}
	task, err := s.repo.GetTaskByID(ctx, taskID)
	if err != nil {
		return nil, err
	}
	if task.BusinessID != businessID || !s.CanReadTask(ctx, userID, businessID, taskID) {
		return nil, domain.ErrUnauthorized
	}
	groups, err := s.targeting.GroupMembers(ctx, businessID)
	if err != nil {
		return nil, err
	}
	names := make([]string, 0, len(groups))
	for name := range groups {
		names = append(names, name)
	}
	sort.Strings(names)
	readable := map[int64]bool{}
	canRead := func(id int64) bool {
		if seen, ok := readable[id]; ok {
			return seen
		}
		readable[id] = s.CanReadTask(ctx, id, businessID, taskID)
		return readable[id]
	}
	out := make([]MentionGroup, 0)
	for _, name := range names {
		if len(out) == maxMentionGroups {
			break
		}
		people := 0
		for _, id := range groups[name] {
			if canRead(id) {
				people++
			}
		}
		if people > 0 {
			out = append(out, MentionGroup{Name: name, People: people})
		}
	}
	return out, nil
}
