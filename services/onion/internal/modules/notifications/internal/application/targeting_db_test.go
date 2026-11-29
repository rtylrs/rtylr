package application_test

import (
	"errors"
	"strings"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/notifications/internal/application"
	"github.com/voxire/onion/internal/modules/notifications/internal/domain"
	"github.com/voxire/onion/internal/testutil"
)

func TestFollowingKeepsAnExplicitChoice(t *testing.T) {
	h := newEmailHarness(t)
	task := domain.Subject{BusinessID: h.biz, App: "flow", SubjectType: "task", SubjectID: 701}

	if err := h.svc.FollowAuto(h.ctx, task, prefOwner, domain.FollowCommenter); err != nil {
		t.Fatal(err)
	}
	if following, known, err := h.svc.Following(h.ctx, task, prefOwner); err != nil || !known || !following {
		t.Fatalf("after commenting: following=%v known=%v err=%v", following, known, err)
	}
	if err := h.svc.SetFollowing(h.ctx, task, prefOwner, false); err != nil {
		t.Fatal(err)
	}
	// Taking part again does not undo Unfollow.
	if err := h.svc.FollowAuto(h.ctx, task, prefOwner, domain.FollowMentioned); err != nil {
		t.Fatal(err)
	}
	follows, err := h.svc.Follows(h.ctx, task)
	if err != nil {
		t.Fatal(err)
	}
	if following, known := follows[prefOwner]; !known || following {
		t.Fatalf("an automatic follow undid Unfollow: %v", follows)
	}
	if err := h.svc.FollowAuto(h.ctx, task, prefOwner, "bribe"); !errors.Is(err, application.ErrInvalidPreference) {
		t.Fatalf("unknown reason: %v", err)
	}
	if err := h.svc.SetFollowing(h.ctx, domain.Subject{BusinessID: h.biz, App: "flow", SubjectType: "task"}, prefOwner, true); !errors.Is(err, application.ErrInvalidPreference) {
		t.Fatalf("missing record: %v", err)
	}
}

func TestLevelsKeywordsAndImportantPeopleAreChecked(t *testing.T) {
	h := newEmailHarness(t)
	project := domain.ScopeLevel{App: "flow", ScopeType: "project", ScopeID: 55, Level: domain.LevelMute}
	if err := h.svc.SetLevel(h.ctx, h.biz, prefOwner, project); err != nil {
		t.Fatal(err)
	}
	levels, err := h.svc.ScopeLevels(h.ctx, h.biz, "flow", "project", 55)
	if err != nil || levels[prefOwner] != domain.LevelMute {
		t.Fatalf("levels: %v, %v", levels, err)
	}
	project.Level = domain.LevelDefault
	if err := h.svc.SetLevel(h.ctx, h.biz, prefOwner, project); err != nil {
		t.Fatal(err)
	}
	if mine, _ := h.svc.Levels(h.ctx, h.biz, prefOwner); len(mine) != 0 {
		t.Fatalf("default did not clear the level: %v", mine)
	}
	project.Level = "loud"
	if err := h.svc.SetLevel(h.ctx, h.biz, prefOwner, project); !errors.Is(err, application.ErrInvalidPreference) {
		t.Fatalf("unknown level: %v", err)
	}

	keywords, err := h.svc.SetKeywords(h.ctx, h.biz, prefOwner, []string{"  walk-in   fridge ", "Fridge", "fridge", "payroll"})
	if err != nil {
		t.Fatal(err)
	}
	if strings.Join(keywords, "|") != "Fridge|payroll|walk-in fridge" {
		t.Fatalf("keywords = %v", keywords)
	}
	tooMany := make([]string, 21)
	for i := range tooMany {
		tooMany[i] = "word" + strings.Repeat("x", i)
	}
	for name, bad := range map[string][]string{"too short": {"a"}, "too long": {strings.Repeat("x", 61)}, "too many": tooMany} {
		if _, err := h.svc.SetKeywords(h.ctx, h.biz, prefOwner, bad); !errors.Is(err, application.ErrInvalidPreference) {
			t.Errorf("%s: %v", name, err)
		}
	}
	watchers, err := h.svc.KeywordWatchers(h.ctx, h.biz)
	if err != nil || len(watchers[prefOwner]) != 3 {
		t.Fatalf("watchers: %v, %v", watchers, err)
	}

	if _, err := h.svc.SetImportantPeople(h.ctx, h.biz, prefOwner, []int64{prefOwner}); !errors.Is(err, application.ErrInvalidPreference) {
		t.Fatalf("yourself: %v", err)
	}
	if _, err := h.svc.SetImportantPeople(h.ctx, h.biz, prefOwner, []int64{987654321}); !errors.Is(err, application.ErrInvalidPreference) {
		t.Fatalf("someone outside the workspace: %v", err)
	}
}

func TestImportantPeopleGetThroughQuietHoursAndPause(t *testing.T) {
	h := newPushHarness(t)
	if err := h.svc.SubscribePush(h.ctx, prefOwner, device(t, 1)); err != nil {
		t.Fatal(err)
	}
	// prefStranger has no access to this business, so make them a member.
	grantMember(t, h.emailHarness, prefStranger)
	if _, err := h.svc.SetImportantPeople(h.ctx, h.biz, prefOwner, []int64{prefStranger}); err != nil {
		t.Fatal(err)
	}
	until := h.now.Add(3 * time.Hour)
	if err := h.svc.Pause(h.ctx, h.biz, prefOwner, &until); err != nil {
		t.Fatal(err)
	}

	// An assignment from the important person, and a comment from them, which
	// is not personal and so waits.
	turnOn(t, h.emailHarness, "flow.task.commented", domain.ChannelEmail, domain.ChannelPush)
	assigned := h.event(h.biz, "flow.task.assigned", 801, true)
	commented := h.event(h.biz, "flow.task.commented", 802, false)

	h.at(6 * time.Minute)
	h.sendDue()
	h.sendPushes()
	if !h.emailedAt(assigned).Valid {
		t.Fatal("an assignment from an important person waited for the pause")
	}
	if len(h.push.sent) != 1 {
		t.Fatalf("pushes during the pause = %d, want only the important one", len(h.push.sent))
	}
	if h.emailedAt(commented).Valid {
		t.Fatal("a plain comment got through the pause")
	}
}

func grantMember(t *testing.T, h *emailHarness, userID int64) {
	t.Helper()
	testutil.GrantBusinessAccess(t, h.db, h.biz, prefOwner, userID)
}

func turnOn(t *testing.T, h *emailHarness, eventType string, channels ...string) {
	t.Helper()
	prefs := make([]domain.Preference, 0, len(channels))
	for _, channel := range channels {
		prefs = append(prefs, domain.Preference{EventType: eventType, Channel: channel, Enabled: true})
	}
	if err := h.svc.SavePreferences(h.ctx, h.biz, prefOwner, prefs, nil); err != nil {
		t.Fatalf("turn on %s: %v", eventType, err)
	}
}
