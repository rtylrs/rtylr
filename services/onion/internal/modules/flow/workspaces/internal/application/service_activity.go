package application

import (
	"context"
	"fmt"
	"strings"
	"unicode"
	"unicode/utf8"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/wsbus"
)

// taskActivityEntry is one history row an update will produce, held between
// computing it from the request and writing it after the update succeeds.
type taskActivityEntry struct {
	kind string
	from string
	to   string
}

// statusChangeEntry reads the task again after a write that can move it to
// another status, and returns it with the History line for the move, if it
// moved. When the read fails the task comes back as it was.
func (s *Service) statusChangeEntry(ctx context.Context, before domain.Task) (domain.Task, taskActivityEntry, bool) {
	after, err := s.repo.GetTaskByID(ctx, before.ID)
	if err != nil {
		logger.Ctx(ctx).Error("failed to read task after a status write, History has no line for it", logger.Error(err))
		return before, taskActivityEntry{}, false
	}
	from, to, changed := domain.StatusChange(before, after)
	return after, taskActivityEntry{"status_changed", from, to}, changed
}

// recordStatusChange writes that line and returns the task as it is now.
func (s *Service) recordStatusChange(ctx context.Context, before domain.Task, actorID int64) domain.Task {
	after, entry, changed := s.statusChangeEntry(ctx, before)
	if !changed {
		return after
	}
	if err := s.repo.LogActivity(ctx, before.ID, actorID, entry.kind, entry.from, entry.to); err != nil {
		logger.Ctx(ctx).Error("failed to log a status change", logger.Error(err))
	}
	return after
}

// assigneeChange is what a reassignment needs in order to announce itself once
// the write has landed: who lost the task, who picked it up, and enough of the
// task to render an inbox row without reading it back.
type assigneeChange struct {
	businessID   int64
	taskID       int64
	workspaceID  int64
	taskTitle    string
	project      string
	projectColor string
	actorID      int64
	previous     int64
	next         int64
}

// announceAssigneeChange is the realtime half of a reassignment.
//
// Both sides get a task event on their own `user:<id>` topic. The previous
// assignee's my-tasks list has to drop the task and the new assignee's has to
// pick it up, and neither of them is subscribed to the `task:<id>` or
// `project:<id>` topics the write already publishes on. A client sitting on My
// tasks or Today subscribes to `workspace:<id>` and `user:<id>` only, so a
// reassignment reached it through no topic at all.
//
// The new assignee also gets an inbox row, which is what makes "you were
// assigned a task" visible outside the flow board. That row is skipped when
// they assigned the task to themselves and already know, and by the shared
// store when they turned assignments off in their notification settings. The
// realtime event is deliberately not gated on either: it is an invalidation
// hint that keeps a list correct rather than a notification, and muting an
// inbox should not leave My tasks stale.
func (s *Service) announceAssigneeChange(ctx context.Context, change assigneeChange) {
	publishUserTaskEvent(change.previous, change.taskID, change.actorID)
	publishUserTaskEvent(change.next, change.taskID, change.actorID)

	// Whoever lost the task no longer needs to act on it.
	if change.previous != 0 && change.previous != change.next {
		s.resolveTaskNotifications(ctx, change.businessID, change.taskID, change.previous, assignedNotification)
		s.resolveTaskNotifications(ctx, change.businessID, change.taskID, change.previous, dueSoonNotification)
	}
	// Followers hear about the handover even when someone takes the task for
	// themselves, the person who had it included.
	s.announceReassignment(ctx, change)

	if change.next == 0 || change.next == change.actorID {
		return
	}

	notification := domain.CreateNotificationInput{
		BusinessID:   change.businessID,
		UserID:       change.next,
		Type:         assignedNotification,
		Title:        assignedNotificationTitle,
		TaskID:       &change.taskID,
		TaskTitle:    change.taskTitle,
		ActorID:      &change.actorID,
		Project:      change.project,
		ProjectColor: change.projectColor,
	}
	if change.workspaceID != 0 {
		notification.WorkspaceID = &change.workspaceID
	}

	// The store publishes `notification.created` to the same user topic, so
	// the inbox badge updates off the same call.
	if notifyErr := s.CreateNotification(ctx, notification); notifyErr != nil {
		logger.Ctx(ctx).Error("announceAssigneeChange: failed to create the assignment notification",
			logger.Error(notifyErr))
	}
}

// notifyTaskRecipient stores one inbox row for one person about a task. It
// reports whether the row was stored: the shared store skips it when the
// person turned this event off or muted the task.
func (s *Service) notifyTaskRecipient(
	ctx context.Context,
	task domain.Task,
	recipientID, actorID int64,
	notificationType, eventType, title, description string,
) bool {
	if recipientID == 0 || recipientID == actorID {
		return false
	}

	taskID := task.ID
	actor := actorID
	notification := domain.CreateNotificationInput{
		BusinessID:   task.BusinessID,
		UserID:       recipientID,
		Type:         notificationType,
		Title:        title,
		Description:  description,
		TaskID:       &taskID,
		TaskTitle:    task.Title,
		ActorID:      &actor,
		Project:      task.ProjectName,
		ProjectColor: task.ProjectColor,
		EventType:    eventType,
	}
	if task.WorkspaceID != 0 {
		workspaceID := task.WorkspaceID
		notification.WorkspaceID = &workspaceID
	}

	created, err := s.createNotification(ctx, notification)
	if err != nil {
		logger.Ctx(ctx).Error("notifyTaskRecipient: failed to create notification",
			logger.Int("owner_id", int(task.OwnerID)),
			logger.Int("task_id", int(task.ID)),
			logger.Int("recipient_id", int(recipientID)),
			logger.String("type", notificationType),
			logger.Error(err))
	}
	return created
}

func mentionedUsernames(content string) []string {
	usernames := make([]string, 0)
	seen := make(map[string]struct{})
	for index := 0; index < len(content); index++ {
		if content[index] != '@' || (index > 0 && isMentionPrefixChar(content[index-1])) {
			continue
		}

		start := index + 1
		if start >= len(content) || !isMentionFirstChar(content[start]) {
			continue
		}
		end := start
		for end < len(content) && isMentionTokenChar(content[end]) {
			end++
		}
		if end == start {
			continue
		}

		username := strings.ToLower(content[start:end])
		if _, found := seen[username]; found {
			index = end - 1
			continue
		}
		seen[username] = struct{}{}
		usernames = append(usernames, username)
		index = end - 1
	}
	return usernames
}

func isMentionTokenChar(character byte) bool {
	return (character >= 'a' && character <= 'z') ||
		(character >= 'A' && character <= 'Z') ||
		(character >= '0' && character <= '9') ||
		character == '.' || character == '_' || character == '-'
}

func isMentionFirstChar(character byte) bool {
	return (character >= 'a' && character <= 'z') ||
		(character >= 'A' && character <= 'Z') ||
		(character >= '0' && character <= '9')
}

func isMentionPrefixChar(character byte) bool {
	return isMentionTokenChar(character) || character == '@'
}

func (s *Service) announceCommentNotifications(ctx context.Context, task domain.Task, actorID int64, content string) {
	// Replying on the task answers any mention waiting for this person there.
	s.resolveTaskNotifications(ctx, task.BusinessID, task.ID, actorID, mentionNotification)

	mentioned := make([]int64, 0)
	seen := make(map[int64]struct{})
	addMentioned := func(recipientID int64) {
		if _, found := seen[recipientID]; found {
			return
		}
		seen[recipientID] = struct{}{}
		mentioned = append(mentioned, recipientID)
	}
	for _, username := range mentionedUsernames(content) {
		recipientID, found, err := s.repo.LookupUserByUsername(ctx, username, task.BusinessID)
		if err != nil {
			logger.Ctx(ctx).Error("announceCommentNotifications: failed to resolve mention",
				logger.Int("owner_id", int(task.OwnerID)),
				logger.Int("task_id", int(task.ID)),
				logger.String("username", username),
				logger.Error(err))
			continue
		}
		if found {
			addMentioned(recipientID)
		}
	}
	for _, recipientID := range s.mentionedProjectMembers(ctx, task, content) {
		addMentioned(recipientID)
	}

	// One comment is one notification per person, the most personal first:
	// a mention, then a group mention, then a keyword, then the comment itself
	// for followers. If someone turned one kind off, the next one down is
	// their fallback, which its own setting then decides. Project levels
	// decide what reaches each person first: Mute keeps none of these,
	// Mentions keeps all but the plain comment.
	audience := s.audienceFor(ctx, task)
	sent := map[int64]bool{}
	for _, recipientID := range mentioned {
		if recipientID == actorID || !levelAllows(audience.level(recipientID), reachMention) {
			continue
		}
		if s.notifyTaskRecipient(ctx, task, recipientID, actorID,
			mentionNotification, "", mentionNotificationTitle, content) {
			sent[recipientID] = true
		}
	}
	for _, recipientID := range s.groupMentioned(ctx, task, content) {
		if recipientID == actorID || sent[recipientID] || !levelAllows(audience.level(recipientID), reachMention) {
			continue
		}
		if s.notifyTaskRecipient(ctx, task, recipientID, actorID,
			mentionNotification, "", mentionNotificationTitle, content) {
			sent[recipientID] = true
		}
	}
	s.notifyKeywords(ctx, task, actorID, content, audience, sent)
	s.notifyFollowers(ctx, task, actorID, audience, sent,
		commentNotification, commentNotificationTitle, content)

	// Taking part in a task means following it from now on.
	s.follow(ctx, task, actorID, followCommenter)
	for _, recipientID := range mentioned {
		s.follow(ctx, task, recipientID, followMentioned)
	}
}

// mentionProjectMemberLimit bounds the member read a comment's mentions are
// matched against. It matches the largest page the project member list serves.
const mentionProjectMemberLimit = 500

// mentionedProjectMembers returns the project members a comment names as
// "@Full Name". The comment box suggests people by their display name, and
// most accounts have no username, so a mention written from the suggestions
// would otherwise reach nobody.
func (s *Service) mentionedProjectMembers(ctx context.Context, task domain.Task, content string) []int64 {
	if task.ProjectID == 0 || !strings.Contains(content, "@") {
		return nil
	}
	members, _, err := s.repo.ListProjectMembers(ctx, task.ProjectID, mentionProjectMemberLimit, 0)
	if err != nil {
		logger.Ctx(ctx).Error("announceCommentNotifications: failed to list project members",
			logger.Int("task_id", int(task.ID)),
			logger.Error(err))
		return nil
	}
	lowered := strings.ToLower(content)
	ids := make([]int64, 0)
	for _, member := range members {
		if containsNameMention(lowered, strings.ToLower(strings.TrimSpace(member.Name))) {
			ids = append(ids, member.UserID)
		}
	}
	return ids
}

// containsNameMention reports whether content holds "@name" as a whole mention:
// not glued to a word before the "@" (an email address) and not running on into
// a longer word after the name ("@Sam" does not mention "Samira").
func containsNameMention(content, name string) bool {
	if name == "" {
		return false
	}
	token := "@" + name
	for offset := 0; offset < len(content); {
		index := strings.Index(content[offset:], token)
		if index < 0 {
			return false
		}
		start := offset + index
		end := start + len(token)
		before := start == 0 || !isMentionPrefixChar(content[start-1])
		next, _ := utf8.DecodeRuneInString(content[end:])
		after := end == len(content) || !(unicode.IsLetter(next) || unicode.IsDigit(next))
		if before && after {
			return true
		}
		offset = start + 1
	}
	return false
}

func (s *Service) announceStatusChange(ctx context.Context, task domain.Task, actorID int64, status string) {
	// A finished or cancelled task asks nothing more of anyone.
	if status == domain.TaskStatusDone || status == domain.TaskStatusCancelled {
		s.resolveTaskNotifications(ctx, task.BusinessID, task.ID, 0, "")
	}
	s.notifyFollowers(ctx, task, actorID, s.audienceFor(ctx, task), map[int64]bool{},
		statusNotification, statusNotificationTitle, status)
}

// publishUserTaskEvent sends a task event to one person's own user topic.
//
// This is the only place a task event reaches a `user:<id>` topic, and it only
// ever addresses the two people a reassignment is about, never a third party's
// topic. Topic authorization is checked once at subscribe time rather than per
// event, and the `user` scope resolves to "the caller must be that user", so a
// self-scoped topic needs no membership reasoning of its own.
//
// userID 0 means the task was unassigned, or was assigned from nobody. There is
// no topic to publish to.
func publishUserTaskEvent(userID, taskID, actorID int64) {
	if userID == 0 {
		return
	}
	wsbus.Publish(wsbus.Event{
		Topic:    fmt.Sprintf("user:%d", userID),
		Type:     taskUpdatedEvent,
		EntityID: taskID,
		ActorID:  actorID,
	})
}

func (s *Service) UpdateTaskStatus(ctx context.Context, input domain.UpdateTaskStatusInput, userID int64) error {
	existing, err := s.repo.GetTaskByID(ctx, input.ID)
	if err != nil {
		return err
	}

	// The my-tasks list filters on status and hides done and cancelled work, so
	// a status change can add or remove the task from the assignee's list.
	defer invalidateUserScope(ctx, assigneeID(existing.AssigneeID))

	announceUnblocked := s.watchUnblocks(ctx, existing.BusinessID, input.ID)
	if updateErr := s.repo.UpdateTaskStatus(ctx, input); updateErr != nil {
		return updateErr
	}
	announceUnblocked(userID)
	s.recordStatusChange(ctx, existing, userID)

	if existing.Status != input.Status {
		notificationTask := existing
		notificationTask.Status = input.Status
		s.announceStatusChange(ctx, notificationTask, userID, input.Status)
	}
	return nil
}
