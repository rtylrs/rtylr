package application

import (
	"context"
	"database/sql"
	"fmt"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/testsupport"
	"github.com/voxire/onion/internal/testutil"
)

func TestContainsWord(t *testing.T) {
	cases := []struct {
		text, word string
		want       bool
	}{
		{"the fridge is warm", "fridge", true},
		{"fridge.", "fridge", true},
		{"refridgerate", "fridge", false},
		{"fridges", "fridge", false},
		{"walk-in fridge door", "fridge door", true},
		{"الثلاجة دافئة", "الثلاجة", true},
		{"الثلاجات", "الثلاجة", false},
		{"anything", "", false},
	}
	for _, tc := range cases {
		if got := containsWord(tc.text, tc.word); got != tc.want {
			t.Errorf("containsWord(%q, %q) = %v, want %v", tc.text, tc.word, got, tc.want)
		}
	}
}

func TestLevelAllows(t *testing.T) {
	for _, tc := range []struct {
		level, reach string
		want         bool
	}{
		{"", reachFollow, true},
		{levelAll, reachFollow, true},
		{levelMentions, reachFollow, false},
		{levelMentions, reachMention, true},
		{levelMentions, reachAssigned, true},
		{levelMute, reachMention, false},
		{levelMute, reachFollow, false},
		{levelMute, reachAssigned, true},
	} {
		if got := levelAllows(tc.level, tc.reach); got != tc.want {
			t.Errorf("levelAllows(%q, %q) = %v, want %v", tc.level, tc.reach, got, tc.want)
		}
	}
}

// followingHarness is a task on its own project with people on it.
type followingHarness struct {
	t         *testing.T
	ctx       context.Context
	db        *sql.DB
	svc       *Service
	targeting *testsupport.Targeting
	task      domain.Task
}

func newFollowingHarness(t *testing.T, title string) *followingHarness {
	t.Helper()
	db := testutil.OpenDB(t)
	ctx := context.Background()
	svc := NewService(ctx, testsupport.NewRepository(db))
	svc.SetNotificationStore(testsupport.NewNotificationStore(db))
	targeting := testsupport.NewTargeting(db)
	svc.SetTargeting(targeting)
	h := &followingHarness{t: t, ctx: ctx, db: db, svc: svc, targeting: targeting}
	h.task = seedTask(ctx, t, svc, title, cacheTestUserB)
	t.Cleanup(func() {
		bg := context.Background()
		_, _ = db.ExecContext(bg, "DELETE FROM hub_notification_follows WHERE business_id = ? AND app = 'flow' AND subject_id = ?", cacheTestBusiness, h.task.ID)
		_, _ = db.ExecContext(bg, "DELETE FROM hub_notification_levels WHERE business_id = ? AND scope_id = ?", cacheTestBusiness, h.task.ProjectID)
		_, _ = db.ExecContext(bg, "DELETE FROM hub_notifications WHERE business_id = ? AND app = 'flow' AND subject_id = ?", cacheTestBusiness, h.task.ID)
	})
	return h
}

// member adds a new person to the task's project.
func (h *followingHarness) member(name string) int64 {
	h.t.Helper()
	id, _ := createNotificationUser(h.ctx, h.t, h.db)
	if name != "" {
		if _, err := h.db.ExecContext(h.ctx, "UPDATE users SET full_name = ? WHERE id = ?", name, id); err != nil {
			h.t.Fatal(err)
		}
	}
	if err := h.svc.AddProjectMember(h.ctx, domain.AddProjectMemberInput{
		ProjectID: h.task.ProjectID, BusinessID: cacheTestBusiness, UserID: id, Role: domain.FlowRoleMember,
	}); err != nil {
		h.t.Fatalf("AddProjectMember: %v", err)
	}
	h.t.Cleanup(func() {
		_, _ = h.db.ExecContext(context.Background(), "DELETE FROM hub_notification_keywords WHERE user_id = ?", id)
	})
	return id
}

func (h *followingHarness) got(userID int64, notificationType string) (domain.Notification, bool) {
	h.t.Helper()
	list, _, err := h.svc.ListNotifications(h.ctx, cacheTestBusiness, userID, 200, 0)
	if err != nil {
		h.t.Fatalf("ListNotifications: %v", err)
	}
	return findNotification(list, notificationType, h.task.ID)
}

func (h *followingHarness) comment(actor int64, text string) {
	h.t.Helper()
	if _, err := h.svc.AddComment(h.ctx, h.task.ID, actor, text); err != nil {
		h.t.Fatalf("AddComment: %v", err)
	}
}

func TestFollowersHearCommentsStatusDueDatesAndReassignment(t *testing.T) {
	h := newFollowingHarness(t, "Order winter stock")
	follower := h.member("")
	newAssignee := h.member(fmt.Sprintf("Karim Saleh %d", time.Now().UnixNano()))
	setInApp(h.ctx, t, h.db, follower, "flow.task.status_changed", true)

	state, err := h.svc.SetTaskFollowing(h.ctx, cacheTestBusiness, follower, h.task.ID, true)
	if err != nil || !state.Following {
		t.Fatalf("follow: %+v, %v", state, err)
	}
	// The assignee and the reporter follow without asking.
	if state.Followers != 3 {
		t.Fatalf("followers = %d, want the assignee, the reporter and the follower", state.Followers)
	}

	h.comment(cacheTestUserA, "Ordered from the usual supplier")
	if _, ok := h.got(follower, commentNotification); !ok {
		t.Fatal("a follower missed a comment")
	}
	if _, ok := h.got(cacheTestUserB, commentNotification); !ok {
		t.Fatal("the assignee missed a comment")
	}

	if err := h.svc.UpdateTaskStatus(h.ctx, domain.UpdateTaskStatusInput{
		ID: h.task.ID, OwnerID: cacheTestUserA, BusinessID: cacheTestBusiness, Status: domain.TaskStatusInProgress,
	}, cacheTestUserA); err != nil {
		t.Fatal(err)
	}
	if _, ok := h.got(follower, statusNotification); !ok {
		t.Fatal("a follower missed a status change")
	}

	due := time.Date(2026, 12, 4, 0, 0, 0, 0, time.UTC)
	if err := h.svc.UpdateTask(h.ctx, domain.UpdateTaskInput{ID: h.task.ID, BusinessID: cacheTestBusiness, DueDate: &due}, cacheTestUserA); err != nil {
		t.Fatal(err)
	}
	if n, ok := h.got(follower, dueChangedNotification); !ok || n.Description != "2026-12-04" {
		t.Fatalf("due date change: %+v, %v", n, ok)
	}

	if err := h.svc.UpdateTask(h.ctx, domain.UpdateTaskInput{ID: h.task.ID, BusinessID: cacheTestBusiness, AssigneeID: &newAssignee}, cacheTestUserA); err != nil {
		t.Fatal(err)
	}
	if _, ok := h.got(newAssignee, assignedNotification); !ok {
		t.Fatal("the new assignee was not told")
	}
	if n, ok := h.got(follower, reassignedNotification); !ok || n.Description == "" {
		t.Fatalf("reassignment: %+v, %v", n, ok)
	}
	// The previous assignee keeps following after the task moves on.
	if _, ok := h.got(cacheTestUserB, reassignedNotification); !ok {
		t.Fatal("the previous assignee stopped hearing about the task")
	}
	// The new assignee heard it as an assignment, not twice.
	if _, ok := h.got(newAssignee, reassignedNotification); ok {
		t.Fatal("the new assignee also got the reassignment update")
	}
	// The person acting never hears about their own change.
	if _, ok := h.got(cacheTestUserA, reassignedNotification); ok {
		t.Fatal("the actor was told about their own reassignment")
	}
}

// Taking a task for yourself is still a handover the people following it
// should hear about, the person who had it most of all.
func TestTakingATaskYourselfTellsTheFollowers(t *testing.T) {
	h := newFollowingHarness(t, "Service the bread oven")
	follower := h.member("")
	if _, err := h.svc.SetTaskFollowing(h.ctx, cacheTestBusiness, follower, h.task.ID, true); err != nil {
		t.Fatal(err)
	}
	actor := cacheTestUserA
	if err := h.svc.UpdateTask(h.ctx, domain.UpdateTaskInput{ID: h.task.ID, BusinessID: cacheTestBusiness, AssigneeID: &actor}, cacheTestUserA); err != nil {
		t.Fatal(err)
	}
	if _, ok := h.got(cacheTestUserB, reassignedNotification); !ok {
		t.Fatal("the previous assignee was not told the task was taken")
	}
	if _, ok := h.got(follower, reassignedNotification); !ok {
		t.Fatal("a follower missed the handover")
	}
	if _, ok := h.got(cacheTestUserA, reassignedNotification); ok {
		t.Fatal("the person who took the task was told about it")
	}
	if _, ok := h.got(cacheTestUserA, assignedNotification); ok {
		t.Fatal("the person who took the task got an assignment row")
	}
}

func TestUnfollowStopsUpdatesButNotMentionsOrAssignments(t *testing.T) {
	h := newFollowingHarness(t, "Fix the till receipt layout")
	if _, err := h.svc.SetTaskFollowing(h.ctx, cacheTestBusiness, cacheTestUserB, h.task.ID, false); err != nil {
		t.Fatal(err)
	}
	h.comment(cacheTestUserA, "Printer width is 80mm")
	if _, ok := h.got(cacheTestUserB, commentNotification); ok {
		t.Fatal("an assignee who unfollowed still got the comment")
	}
	commenter := h.member("")
	h.comment(commenter, "Agreed")
	// Commenting makes you follow, but never undoes an explicit Unfollow.
	h.comment(cacheTestUserA, "Thanks both")
	if _, ok := h.got(commenter, commentNotification); !ok {
		t.Fatal("someone who commented did not start following")
	}
	if _, ok := h.got(cacheTestUserB, commentNotification); ok {
		t.Fatal("taking part undid an explicit Unfollow")
	}
	state, err := h.svc.TaskFollowState(h.ctx, cacheTestBusiness, cacheTestUserB, h.task.ID)
	if err != nil || state.Following {
		t.Fatalf("state after unfollow: %+v, %v", state, err)
	}
}

func TestProjectLevelsDecideWhatReachesEachPerson(t *testing.T) {
	h := newFollowingHarness(t, "Clean the coffee machine")
	everything := h.member("")
	mentionsOnly := h.member("")
	muted := h.member("")
	for user, level := range map[int64]string{everything: levelAll, mentionsOnly: levelMentions, muted: levelMute} {
		if err := h.targeting.SetProjectLevel(h.ctx, cacheTestBusiness, user, h.task.ProjectID, level); err != nil {
			t.Fatal(err)
		}
	}
	for _, user := range []int64{mentionsOnly, muted} {
		if _, err := h.svc.SetTaskFollowing(h.ctx, cacheTestBusiness, user, h.task.ID, true); err != nil {
			t.Fatal(err)
		}
	}

	h.comment(cacheTestUserA, "Descaled it this morning")
	if _, ok := h.got(everything, commentNotification); !ok {
		t.Fatal("All did not hear about a task they never followed")
	}
	if _, ok := h.got(mentionsOnly, commentNotification); ok {
		t.Fatal("Mentions only heard a plain comment")
	}
	if _, ok := h.got(muted, commentNotification); ok {
		t.Fatal("Mute heard a plain comment")
	}

	h.comment(cacheTestUserA, "@project the machine is back")
	if _, ok := h.got(mentionsOnly, mentionNotification); !ok {
		t.Fatal("Mentions only missed a group mention")
	}
	if _, ok := h.got(muted, mentionNotification); ok {
		t.Fatal("a muted project heard a group mention")
	}

	if err := h.svc.UpdateTask(h.ctx, domain.UpdateTaskInput{ID: h.task.ID, BusinessID: cacheTestBusiness, AssigneeID: &muted}, cacheTestUserA); err != nil {
		t.Fatal(err)
	}
	if _, ok := h.got(muted, assignedNotification); !ok {
		t.Fatal("Mute still hears assignments to them")
	}
}

func TestGroupMentionsAndKeywordsReachOnlyPeopleWhoCanSeeTheTask(t *testing.T) {
	h := newFollowingHarness(t, "Restock the display fridge")
	cook := h.member("")
	outsider, _ := createNotificationUser(h.ctx, t, h.db) // in the business, not on the project
	watcher := h.member("")
	h.targeting.Groups = map[string][]int64{"kitchen": {cook, outsider}}

	groups, err := h.svc.MentionGroups(h.ctx, cacheTestBusiness, cacheTestUserA, h.task.ID)
	if err != nil || len(groups) != 1 || groups[0].Name != "kitchen" || groups[0].People != 1 {
		t.Fatalf("mention groups = %+v, %v; want kitchen reaching only the cook", groups, err)
	}
	if _, err := h.svc.MentionGroups(h.ctx, cacheTestBusiness, outsider, h.task.ID); err == nil {
		t.Fatal("someone who cannot see the task listed its groups")
	}

	h.comment(cacheTestUserA, "@Kitchen please check the temperature")
	if _, ok := h.got(cook, mentionNotification); !ok {
		t.Fatal("a group member on the project missed the group mention")
	}
	if _, ok := h.got(outsider, mentionNotification); ok {
		t.Fatal("a group mention reached someone who cannot see the task")
	}

	for _, user := range []int64{watcher, outsider, cacheTestUserA} {
		if err := h.targeting.SetKeywords(h.ctx, cacheTestBusiness, user, []string{"Fridge"}); err != nil {
			t.Fatal(err)
		}
		t.Cleanup(func() {
			_, _ = h.db.ExecContext(context.Background(), "DELETE FROM hub_notification_keywords WHERE user_id = ?", user)
		})
	}
	h.comment(cacheTestUserA, "The fridge door seal is torn")
	n, ok := h.got(watcher, keywordNotification)
	if !ok || n.Title != "Fridge" {
		t.Fatalf("keyword: %+v, %v", n, ok)
	}
	if _, ok := h.got(outsider, keywordNotification); ok {
		t.Fatal("a keyword reached someone who cannot see the task")
	}
	if _, ok := h.got(cacheTestUserA, keywordNotification); ok {
		t.Fatal("the author was told about their own keyword")
	}
	// A renamed title is checked too.
	renamed := "Fridge thermometer"
	if err := h.svc.UpdateTask(h.ctx, domain.UpdateTaskInput{ID: h.task.ID, BusinessID: cacheTestBusiness, Title: renamed}, cacheTestUserB); err != nil {
		t.Fatal(err)
	}
	list, _, err := h.svc.ListNotifications(h.ctx, cacheTestBusiness, watcher, 200, 0)
	if err != nil {
		t.Fatal(err)
	}
	count := 0
	for _, n := range list {
		if n.Type == keywordNotification && n.TaskID != nil && *n.TaskID == h.task.ID {
			count++
		}
	}
	if count != 2 {
		t.Fatalf("keyword notifications = %d, want one for the comment and one for the new title", count)
	}
}

func TestFollowingNeedsAccessToTheTask(t *testing.T) {
	h := newFollowingHarness(t, "Book the window cleaner")
	outsider, _ := createNotificationUser(h.ctx, t, h.db)
	if _, err := h.svc.SetTaskFollowing(h.ctx, cacheTestBusiness, outsider, h.task.ID, true); err == nil {
		t.Fatal("someone who cannot see the task followed it")
	}
	if _, err := h.svc.TaskFollowState(h.ctx, 999999, cacheTestUserB, h.task.ID); err == nil {
		t.Fatal("follow state answered for another business")
	}
}
