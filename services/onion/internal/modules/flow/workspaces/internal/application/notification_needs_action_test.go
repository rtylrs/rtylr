package application

import (
	"context"
	"database/sql"
	"errors"
	"testing"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/testsupport"
	"github.com/voxire/onion/internal/testutil"
)

type inboxRow struct {
	found, needsAction, resolved bool
	count                        int
}

// inboxState reads a recipient's Flow rows of one kind for a task straight from
// the shared store, where needs-action and done live. Only rows shown in the
// inbox count; a row kept for email alone is not there.
func inboxState(ctx context.Context, t *testing.T, db *sql.DB, userID, taskID int64, kind string) inboxRow {
	t.Helper()
	var row inboxRow
	err := db.QueryRowContext(ctx, `
		SELECT COUNT(*), COALESCE(MAX(needs_action), 0), COALESCE(MIN(resolved_at IS NOT NULL), 0)
		FROM hub_notifications
		WHERE app = 'flow' AND business_id = ? AND user_id = ? AND subject_type = 'task' AND subject_id = ? AND event_type = ?
		  AND show_in_app = TRUE`,
		cacheTestBusiness, userID, taskID, notificationEventTypes[kind]).Scan(&row.count, &row.needsAction, &row.resolved)
	if err != nil && !errors.Is(err, sql.ErrNoRows) {
		t.Fatalf("read %s rows for user %d: %v", kind, userID, err)
	}
	row.found = row.count > 0
	return row
}

// setInApp switches one event on or off in the app for a person in the test
// business, as the notification settings page does, until the test ends.
func setInApp(ctx context.Context, t *testing.T, db *sql.DB, userID int64, eventType string, enabled bool) {
	t.Helper()
	if err := testsupport.NewNotificationStore(db).SetInApp(ctx, cacheTestBusiness, userID, eventType, enabled); err != nil {
		t.Fatalf("set %s for user %d: %v", eventType, userID, err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(context.Background(),
			"DELETE FROM hub_notification_preferences WHERE business_id = ? AND user_id = ? AND event_type = ?",
			cacheTestBusiness, userID, eventType)
	})
}

func newNotifyingService(ctx context.Context, db *sql.DB) *Service {
	svc := NewService(ctx, testsupport.NewRepository(db))
	svc.SetNotificationStore(testsupport.NewNotificationStore(db))
	return svc
}

func TestCreateTaskTellsTheAssigneeAndWaitsForThem(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	svc := newNotifyingService(ctx, db)
	assignee, _ := createNotificationUser(ctx, t, db)

	task := seedTask(ctx, t, svc, "created for someone", assignee)

	row := inboxState(ctx, t, db, assignee, task.ID, assignedNotification)
	if row.count != 1 || !row.needsAction || row.resolved {
		t.Fatalf("assignee rows = %+v, want one open needs-action assignment", row)
	}
	if mine := inboxState(ctx, t, db, cacheTestUserA, task.ID, assignedNotification); mine.found {
		t.Error("the creator was told about a task they assigned")
	}
	var link string
	if err := db.QueryRowContext(ctx,
		"SELECT COALESCE(link,'') FROM hub_notifications WHERE app='flow' AND user_id = ? AND subject_id = ?",
		assignee, task.ID).Scan(&link); err != nil {
		t.Fatalf("read link: %v", err)
	}
	if want := "/flow/task/" + itoa(task.ID); link != want {
		t.Errorf("link = %q, want %q", link, want)
	}
}

func TestCommentMentioningTheAssigneeIsOneNotification(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	svc := newNotifyingService(ctx, db)
	assignee, username := createNotificationUser(ctx, t, db)
	task := seedTask(ctx, t, svc, "mention the assignee", assignee)

	if _, err := svc.AddComment(ctx, task.ID, cacheTestUserA, "@"+username+" can you check this?"); err != nil {
		t.Fatalf("AddComment: %v", err)
	}
	if row := inboxState(ctx, t, db, assignee, task.ID, mentionNotification); row.count != 1 || !row.needsAction {
		t.Errorf("mention rows = %+v, want one needs-action mention", row)
	}
	if row := inboxState(ctx, t, db, assignee, task.ID, commentNotification); row.found {
		t.Error("the mentioned assignee also got a separate comment notification")
	}
}

func TestMentionedAssigneeWithMentionsOffStillHearsAboutTheComment(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	svc := newNotifyingService(ctx, db)
	assignee, username := createNotificationUser(ctx, t, db)
	task := seedTask(ctx, t, svc, "mentions muted", assignee)
	setInApp(ctx, t, db, assignee, "flow.task.mentioned", false)

	if _, err := svc.AddComment(ctx, task.ID, cacheTestUserA, "@"+username+" ping"); err != nil {
		t.Fatalf("AddComment: %v", err)
	}
	mention := inboxState(ctx, t, db, assignee, task.ID, mentionNotification)
	comment := inboxState(ctx, t, db, assignee, task.ID, commentNotification)
	if mention.found || comment.count != 1 {
		t.Fatalf("mention %d, comment %d rows, want only the comment", mention.count, comment.count)
	}
}

func TestReplyingAnswersTheMention(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	svc := newNotifyingService(ctx, db)
	mentioned, username := createNotificationUser(ctx, t, db)
	task := seedTask(ctx, t, svc, "needs an answer", cacheTestUserB)

	if _, err := svc.AddComment(ctx, task.ID, cacheTestUserA, "@"+username+" thoughts?"); err != nil {
		t.Fatalf("AddComment: %v", err)
	}
	if row := inboxState(ctx, t, db, mentioned, task.ID, mentionNotification); !row.found || row.resolved {
		t.Fatalf("mention before the reply = %+v, want open", row)
	}
	if _, err := svc.AddComment(ctx, task.ID, mentioned, "Looks good."); err != nil {
		t.Fatalf("reply: %v", err)
	}
	if row := inboxState(ctx, t, db, mentioned, task.ID, mentionNotification); !row.resolved {
		t.Error("replying on the task left the mention open")
	}
	if row := inboxState(ctx, t, db, cacheTestUserB, task.ID, assignedNotification); row.resolved {
		t.Error("someone else's reply settled the assignee's assignment")
	}
}

func TestReassigningSettlesThePreviousAssigneesRow(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	svc := newNotifyingService(ctx, db)
	first, _ := createNotificationUser(ctx, t, db)
	second, _ := createNotificationUser(ctx, t, db)
	task := seedTask(ctx, t, svc, "changes hands", first)

	if err := svc.UpdateTask(ctx, domain.UpdateTaskInput{
		ID: task.ID, OwnerID: cacheTestUserA, BusinessID: cacheTestBusiness, AssigneeID: &second,
	}, cacheTestUserA); err != nil {
		t.Fatalf("UpdateTask: %v", err)
	}
	if row := inboxState(ctx, t, db, first, task.ID, assignedNotification); !row.resolved {
		t.Error("the previous assignee still has the task under Needs you")
	}
	if row := inboxState(ctx, t, db, second, task.ID, assignedNotification); !row.found || row.resolved {
		t.Errorf("new assignee row = %+v, want open", row)
	}
}

func TestFinishingATaskSettlesEveryoneWaitingOnIt(t *testing.T) {
	for _, status := range []string{domain.TaskStatusDone, domain.TaskStatusCancelled} {
		t.Run(status, func(t *testing.T) {
			db := testutil.OpenDB(t)
			ctx := context.Background()
			svc := newNotifyingService(ctx, db)
			assignee, _ := createNotificationUser(ctx, t, db)
			mentioned, username := createNotificationUser(ctx, t, db)
			task := seedTask(ctx, t, svc, "finish line "+status, assignee)
			if _, err := svc.AddComment(ctx, task.ID, cacheTestUserA, "@"+username+" fyi"); err != nil {
				t.Fatalf("AddComment: %v", err)
			}

			if err := svc.UpdateTaskStatus(ctx, domain.UpdateTaskStatusInput{
				ID: task.ID, OwnerID: cacheTestUserA, BusinessID: cacheTestBusiness, Status: status,
			}, cacheTestUserA); err != nil {
				t.Fatalf("UpdateTaskStatus: %v", err)
			}
			if row := inboxState(ctx, t, db, assignee, task.ID, assignedNotification); !row.resolved {
				t.Error("the assignment is still open on a finished task")
			}
			if row := inboxState(ctx, t, db, mentioned, task.ID, mentionNotification); !row.resolved {
				t.Error("the mention is still open on a finished task")
			}
		})
	}
}

func TestMovingATaskForwardKeepsItOpen(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	svc := newNotifyingService(ctx, db)
	assignee, _ := createNotificationUser(ctx, t, db)
	task := seedTask(ctx, t, svc, "in progress only", assignee)

	if err := svc.UpdateTaskStatus(ctx, domain.UpdateTaskStatusInput{
		ID: task.ID, OwnerID: cacheTestUserA, BusinessID: cacheTestBusiness, Status: domain.TaskStatusInProgress,
	}, cacheTestUserA); err != nil {
		t.Fatalf("UpdateTaskStatus: %v", err)
	}
	if row := inboxState(ctx, t, db, assignee, task.ID, assignedNotification); row.resolved {
		t.Error("starting the task settled the assignment; only finishing should")
	}
}
