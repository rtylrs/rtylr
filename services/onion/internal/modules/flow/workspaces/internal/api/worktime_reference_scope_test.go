package api_test

import (
	"context"
	"testing"

	flowworkspaces "github.com/voxire/onion/internal/modules/flow/workspaces"
	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/api"
	"github.com/voxire/onion/internal/testutil/flowhrtime"
	flowtimev2 "github.com/voxire/voxie/gen/go/flow/time/v2"
)

// Time is logged on a project and task the person can open. A line keeps what
// it already names, so hours stay correctable after someone leaves a project.
func TestWorkDayLinesNameWorkTheCallerCanOpen(t *testing.T) {
	shared := newScopeFixture(t)
	mine, hidden := shared.seed(t), shared.seed(t)
	db := shared.db
	if _, err := db.Exec("DELETE FROM flow_project_members WHERE project_id = ? AND user_id <> ?", hidden.projectID, scopeOwnerA); err != nil {
		t.Fatal(err)
	}
	foreignProject := scopeExec(t, db, `INSERT INTO flow_projects (workspace_id, owner_id, business_id, name, visibility, created_by) VALUES (0, ?, ?, 'Foreign', 'private', ?)`,
		scopeOwnerB, scopeBusinessB, scopeOwnerB)
	foreignTask := scopeExec(t, db, `INSERT INTO flow_tasks (project_id, workspace_id, owner_id, reporter_id, business_id, title) VALUES (?, 0, ?, ?, ?, 'Foreign')`,
		foreignProject, scopeOwnerB, scopeOwnerB, scopeBusinessB)
	t.Cleanup(func() {
		_, _ = db.Exec("DELETE FROM flow_tasks WHERE id = ?", foreignTask)
		_, _ = db.Exec("DELETE FROM flow_projects WHERE id = ?", foreignProject)
		_, _ = db.Exec("DELETE FROM hr_time_entries WHERE business_id = ?", scopeBusinessA)
		_, _ = db.Exec("DELETE FROM flow_work_days WHERE business_id = ?", scopeBusinessA)
	})

	module := flowworkspaces.NewModule(context.Background(), db)
	module.SetWorkDayLineStore(flowhrtime.New(context.Background(), db))
	module.Service().SetHubProfileResolver(scopeProfiles{})
	handler := api.NewWorkTimeAPIV2(module.Service())
	minutes := int32(30)

	newDay := func(userID int64) int64 {
		t.Helper()
		day, err := handler.UpsertWorkDay(scopeCtx(userID, scopeBusinessA), &flowtimev2.UpsertWorkDayRequest{Date: "2026-10-02", Timezone: "UTC", WorkMode: "onsite"})
		if err != nil {
			t.Fatalf("work day of %d: %v", userID, err)
		}
		return day.WorkDay.Id
	}
	create := func(userID, dayID, projectID, taskID int64) (int64, error) {
		res, err := handler.CreateWorkDayLine(scopeCtx(userID, scopeBusinessA), &flowtimev2.CreateWorkDayLineRequest{
			WorkDayId: dayID, ProjectId: &projectID, TaskId: &taskID, DurationMinutes: &minutes,
		})
		if err != nil {
			return 0, err
		}
		return res.Line.Id, nil
	}

	for _, userID := range []int64{scopeOwnerA, scopeAdminA, scopeLeadA, scopeMemberA, scopeViewerA} {
		dayID := newDay(userID)
		if _, err := create(userID, dayID, mine.projectID, mine.taskID); err != nil {
			t.Errorf("user %d on an open project: %v", userID, err)
		}
		_, projectErr := create(userID, dayID, foreignProject, 0)
		assertPermissionDenied(t, projectErr, "line on another business's project")
		_, taskErr := create(userID, dayID, mine.projectID, foreignTask)
		assertPermissionDenied(t, taskErr, "line on another business's task")
	}
	dayID := newDay(scopeMemberA)
	_, err := create(scopeMemberA, dayID, hidden.projectID, 0)
	assertPermissionDenied(t, err, "line on a project the member cannot open")
	_, err = create(scopeMemberA, dayID, mine.projectID, hidden.taskID)
	assertPermissionDenied(t, err, "line on a task the member cannot open")
	outsiderDay := newDay(scopeInvitee)
	_, err = create(scopeInvitee, outsiderDay, mine.projectID, 0)
	assertPermissionDenied(t, err, "line by a colleague on no project")

	lineID, err := create(scopeMemberA, dayID, mine.projectID, mine.taskID)
	if err != nil {
		t.Fatal(err)
	}
	update := func(projectID, taskID int64) error {
		_, updateErr := handler.UpdateWorkDayLine(scopeCtx(scopeMemberA, scopeBusinessA), &flowtimev2.UpdateWorkDayLineRequest{
			Id: lineID, ProjectId: &projectID, TaskId: &taskID, DurationMinutes: &minutes,
		})
		return updateErr
	}
	assertPermissionDenied(t, update(foreignProject, mine.taskID), "line moved to another business's project")
	assertPermissionDenied(t, update(mine.projectID, foreignTask), "line moved to another business's task")
	assertPermissionDenied(t, update(hidden.projectID, mine.taskID), "line moved to a project the member cannot open")
	if _, err := db.Exec("DELETE FROM flow_project_members WHERE project_id = ? AND user_id = ?", mine.projectID, scopeMemberA); err != nil {
		t.Fatal(err)
	}
	if err := update(mine.projectID, mine.taskID); err != nil {
		t.Errorf("correcting hours after leaving the project: %v", err)
	}
}
