package application

import (
	"context"
	"testing"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/testutil"
)

// Flow names who should hear about a task; the shared notification settings
// decide whether they do. These cover the Flow events against those settings.

func TestAssignmentRespectsTheSharedSetting(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	svc := newNotifyingService(ctx, db)
	assignee, _ := createNotificationUser(ctx, t, db)
	setInApp(ctx, t, db, assignee, "flow.task.assigned", false)

	task := seedTask(ctx, t, svc, "assigned quietly", assignee)

	if row := inboxState(ctx, t, db, assignee, task.ID, assignedNotification); row.found {
		t.Fatalf("assignee rows = %+v, want none with assignments off", row)
	}
}

func TestStatusChangesReachTheAssigneeByDefault(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	svc := newNotifyingService(ctx, db)
	assignee, _ := createNotificationUser(ctx, t, db)
	task := seedTask(ctx, t, svc, "moves along", assignee)

	if err := svc.UpdateTaskStatus(ctx, domain.UpdateTaskStatusInput{
		ID: task.ID, OwnerID: cacheTestUserA, BusinessID: cacheTestBusiness, Status: domain.TaskStatusInProgress,
	}, cacheTestUserA); err != nil {
		t.Fatalf("UpdateTaskStatus: %v", err)
	}

	if row := inboxState(ctx, t, db, assignee, task.ID, statusNotification); !row.found || row.needsAction {
		t.Fatalf("status rows = %+v, want one update by default", row)
	}

	setInApp(ctx, t, db, assignee, "flow.task.status_changed", false)
	if err := svc.UpdateTaskStatus(ctx, domain.UpdateTaskStatusInput{
		ID: task.ID, OwnerID: cacheTestUserA, BusinessID: cacheTestBusiness, Status: domain.TaskStatusInReview,
	}, cacheTestUserA); err != nil {
		t.Fatalf("UpdateTaskStatus: %v", err)
	}
	if row := inboxState(ctx, t, db, assignee, task.ID, statusNotification); row.count != 1 {
		t.Fatalf("status rows = %+v, want no new row once turned off", row)
	}
}

func TestCommentsRespectTheSharedSetting(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	svc := newNotifyingService(ctx, db)
	assignee, username := createNotificationUser(ctx, t, db)
	task := seedTask(ctx, t, svc, "comments off", assignee)
	setInApp(ctx, t, db, assignee, "flow.task.commented", false)

	if _, err := svc.AddComment(ctx, task.ID, cacheTestUserA, "Progress update."); err != nil {
		t.Fatalf("AddComment: %v", err)
	}
	if row := inboxState(ctx, t, db, assignee, task.ID, commentNotification); row.found {
		t.Fatalf("comment rows = %+v, want none with comments off", row)
	}

	// A mention still reaches them: it is its own event.
	if _, err := svc.AddComment(ctx, task.ID, cacheTestUserA, "@"+username+" can you look?"); err != nil {
		t.Fatalf("AddComment with mention: %v", err)
	}
	if row := inboxState(ctx, t, db, assignee, task.ID, mentionNotification); row.count != 1 {
		t.Fatalf("mention rows = %+v, want one", row)
	}
}

func TestMentionsAndCommentsBothOffMeansNothing(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	svc := newNotifyingService(ctx, db)
	assignee, username := createNotificationUser(ctx, t, db)
	task := seedTask(ctx, t, svc, "both off", assignee)
	setInApp(ctx, t, db, assignee, "flow.task.mentioned", false)
	setInApp(ctx, t, db, assignee, "flow.task.commented", false)

	if _, err := svc.AddComment(ctx, task.ID, cacheTestUserA, "@"+username+" ping"); err != nil {
		t.Fatalf("AddComment: %v", err)
	}
	mention := inboxState(ctx, t, db, assignee, task.ID, mentionNotification)
	comment := inboxState(ctx, t, db, assignee, task.ID, commentNotification)
	if mention.found || comment.found {
		t.Fatalf("mention %+v, comment %+v, want neither", mention, comment)
	}
}

func TestAMutedTaskSendsNothing(t *testing.T) {
	db := testutil.OpenDB(t)
	ctx := context.Background()
	svc := newNotifyingService(ctx, db)
	assignee, username := createNotificationUser(ctx, t, db)
	task := seedTask(ctx, t, svc, "muted task", assignee)

	var assignmentID int64
	if err := db.QueryRowContext(ctx, `
		SELECT id FROM hub_notifications
		WHERE app = 'flow' AND business_id = ? AND user_id = ? AND subject_type = 'task' AND subject_id = ?`,
		cacheTestBusiness, assignee, task.ID).Scan(&assignmentID); err != nil {
		t.Fatalf("read the assignment row: %v", err)
	}
	if _, err := db.ExecContext(ctx, `
		INSERT INTO hub_notification_mutes (business_id, user_id, app, subject_type, subject_id)
		VALUES (?, ?, 'flow', 'task', ?)`, cacheTestBusiness, assignee, task.ID); err != nil {
		t.Fatalf("mute: %v", err)
	}
	t.Cleanup(func() {
		_, _ = db.ExecContext(context.Background(),
			"DELETE FROM hub_notification_mutes WHERE user_id = ? AND subject_id = ?", assignee, task.ID)
	})

	if _, err := svc.AddComment(ctx, task.ID, cacheTestUserA, "@"+username+" any news?"); err != nil {
		t.Fatalf("AddComment: %v", err)
	}
	mention := inboxState(ctx, t, db, assignee, task.ID, mentionNotification)
	comment := inboxState(ctx, t, db, assignee, task.ID, commentNotification)
	if mention.found || comment.found {
		t.Fatalf("mention %+v, comment %+v on a muted task, want neither", mention, comment)
	}
}
