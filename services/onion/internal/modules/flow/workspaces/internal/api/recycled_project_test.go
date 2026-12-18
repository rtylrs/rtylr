package api_test

import (
	"context"
	"errors"
	"fmt"
	"net/http"
	"strings"
	"testing"
	"time"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/api"
	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/platform/onekiterrors"
	"github.com/voxire/onion/internal/testutil"
	flowcyclev2 "github.com/voxire/voxie/gen/go/flow/cycle/v2"
	projectv2 "github.com/voxire/voxie/gen/go/flow/project/v2"
	taskv1 "github.com/voxire/voxie/gen/go/flow/task/v1"
	taskv2 "github.com/voxire/voxie/gen/go/flow/task/v2"
)

const (
	binRefusesNewTasks = "This project is in the recycle bin. Restore it to add tasks."
	binRestoreFirst    = "This project is in the recycle bin. Restore it first."
)

func (f *roleFixture) archiveTask(t *testing.T, taskID int64) {
	t.Helper()
	archived := true
	if _, err := f.taskAPI.UpdateTask(ctxAs(roleMemberID), &taskv1.UpdateTaskRequest{
		Id: taskID, Body: &taskv1.UpdateTaskBody{Archived: &archived},
	}); err != nil {
		t.Fatalf("archive task: %v", err)
	}
}

func (f *roleFixture) recycleProject(t *testing.T) {
	t.Helper()
	if _, err := f.projAPI.ArchiveProject(ctxAs(roleOwnerID), &projectv2.ArchiveProjectRequest{Id: f.projID}); err != nil {
		t.Fatalf("ArchiveProject: %v", err)
	}
}

func (f *roleFixture) projectTasks(t *testing.T) (total, archived int) {
	t.Helper()
	if err := testutil.OpenDB(t).QueryRow("SELECT COUNT(*), COALESCE(SUM(archived), 0) FROM flow_tasks WHERE project_id = ?", f.projID).
		Scan(&total, &archived); err != nil {
		t.Fatal(err)
	}
	return total, archived
}

func (f *roleFixture) projectCycles(t *testing.T) (total int) {
	t.Helper()
	if err := testutil.OpenDB(t).QueryRow("SELECT COUNT(*) FROM flow_cycles WHERE project_id = ?", f.projID).Scan(&total); err != nil {
		t.Fatal(err)
	}
	return total
}

type wayIn struct {
	name string
	want string
	call func(ctx context.Context) error
}

// waysIn is every request that puts a task or a cycle in a project, or brings a
// task back.
func (f *roleFixture) waysIn(parent, archived int64) []wayIn {
	v2 := api.NewTaskAPIV2(f.service)
	live := false
	return []wayIn{
		{"new task", binRefusesNewTasks, func(ctx context.Context) error {
			_, err := v2.CreateTask(ctx, &taskv2.CreateTaskRequest{ProjectId: f.projID, Title: "New"})
			return err
		}},
		{"new task under a parent", binRefusesNewTasks, func(ctx context.Context) error {
			_, err := v2.CreateTask(ctx, &taskv2.CreateTaskRequest{ProjectId: f.projID, ParentTaskId: &parent, Title: "New"})
			return err
		}},
		{"new task, v1", binRefusesNewTasks, func(ctx context.Context) error {
			_, err := f.taskAPI.CreateTask(ctx, &taskv1.CreateTaskRequest{WorkspaceId: &f.wsID, ProjectId: &f.projID, Title: "New"})
			return err
		}},
		{"subtask", binRefusesNewTasks, func(ctx context.Context) error {
			_, err := v2.CreateSubtask(ctx, &taskv2.CreateSubtaskRequest{ParentTaskId: &parent, Title: "New"})
			return err
		}},
		{"subtask, v1", binRefusesNewTasks, func(ctx context.Context) error {
			_, err := f.taskAPI.CreateSubtask(ctx, &taskv1.CreateSubtaskRequest{ParentTaskId: &parent, Title: "New"})
			return err
		}},
		{"duplicate", binRefusesNewTasks, func(ctx context.Context) error {
			_, err := v2.DuplicateTask(ctx, &taskv2.DuplicateTaskRequest{Id: parent})
			return err
		}},
		{"import", binRefusesNewTasks, func(ctx context.Context) error {
			_, err := v2.ImportTasks(ctx, &taskv2.ImportTasksRequest{ProjectId: f.projID, Rows: []*taskv2.ImportTaskRow{{Title: "New"}}})
			return err
		}},
		{"restore an archived task", binRestoreFirst, func(ctx context.Context) error {
			_, err := v2.UpdateTask(ctx, &taskv2.UpdateTaskRequest{Id: archived, Body: &taskv2.UpdateTaskBody{Archived: &live}})
			return err
		}},
		{"restore an archived task, v1", binRestoreFirst, func(ctx context.Context) error {
			_, err := f.taskAPI.UpdateTask(ctx, &taskv1.UpdateTaskRequest{Id: archived, Body: &taskv1.UpdateTaskBody{Archived: &live}})
			return err
		}},
		{"new cycle", binRestoreFirst, func(ctx context.Context) error {
			_, err := api.NewCycleAPIV2(f.service).CreateCycle(ctx, &flowcyclev2.CreateCycleRequest{ProjectId: &f.projID, Name: "New", StartDate: "2027-01-04", EndDate: "2027-01-15"})
			return err
		}},
	}
}

func TestRecycledProjectTakesNothingNew(t *testing.T) {
	f := newRoleFixture(t)
	parent, archived := f.newTask(t), f.newTask(t)
	f.archiveTask(t, archived)
	f.recycleProject(t)

	for _, way := range f.waysIn(parent, archived) {
		for role, userID := range map[string]int64{"owner": roleOwnerID, "admin": roleManagerID, "member": roleMemberID} {
			err := way.call(ctxAs(userID))
			var public *onekiterrors.PublicError
			if !errors.As(err, &public) || public.HTTPStatusCode() != http.StatusConflict || public.PublicMessage() != way.want {
				t.Errorf("%s as %s: %v, want 409 %q", way.name, role, err, way.want)
			}
		}
		// Without the role the answer says nothing about the recycle bin.
		for _, userID := range []int64{roleViewerID, roleStrangerID} {
			if err := way.call(ctxAs(userID)); err == nil || strings.Contains(err.Error(), "recycle bin") {
				t.Errorf("%s as %d: %v, want permission denied", way.name, userID, err)
			}
		}
	}
	if total, gone := f.projectTasks(t); total != 2 || gone != 1 {
		t.Errorf("the project holds %d tasks, %d archived, want 2 and 1", total, gone)
	}
	if n := f.projectCycles(t); n != 0 {
		t.Errorf("the project holds %d cycles, want none", n)
	}

	// A task without a project goes to My tasks, whatever is in the bin.
	if _, err := api.NewTaskAPIV2(f.service).CreateTask(ctxAs(roleMemberID), &taskv2.CreateTaskRequest{Title: "Mine"}); err != nil {
		t.Errorf("a task for My tasks: %v", err)
	}
}

// A task stays in its project, so neither a new parent nor a cycle takes one
// into a recycled project.
func TestRecycledProjectIsNotReachedFromAnotherProject(t *testing.T) {
	f := newRoleFixture(t)
	parent := f.newTask(t)
	binCycle := f.newCycle(t, testutil.BusinessID, f.projID, "Recycled")
	f.recycleProject(t)

	created, err := f.projAPI.CreateProject(ctxAs(roleOwnerID), &projectv2.CreateProjectRequest{Name: "Live project", Icon: "folder", Color: "#64C5B9"})
	if err != nil {
		t.Fatal(err)
	}
	live := created.Project.Id
	v2 := api.NewTaskAPIV2(f.service)
	res, err := v2.CreateTask(ctxAs(roleOwnerID), &taskv2.CreateTaskRequest{ProjectId: live, Title: "Live task"})
	if err != nil {
		t.Fatal(err)
	}
	task := res.Task.Id
	t.Cleanup(func() { _ = f.repo.DeleteTask(context.Background(), task, testutil.BusinessID) })
	cycles := api.NewCycleAPIV2(f.service)
	liveCycle := f.newCycle(t, testutil.BusinessID, live, "Live")

	if _, err := v2.SetTaskParent(ctxAs(roleOwnerID), &taskv2.SetTaskParentRequest{Id: task, Body: &taskv2.SetTaskParentBody{ParentId: &parent}}); err == nil {
		t.Error("a parent in the recycled project was accepted")
	}
	if _, err := cycles.MoveCycleTask(ctxAs(roleOwnerID), &flowcyclev2.MoveCycleTaskRequest{TaskId: &task, CycleId: &binCycle}); err == nil {
		t.Error("a cycle of the recycled project was accepted")
	}
	if _, err := cycles.MoveCycleTask(ctxAs(roleOwnerID), &flowcyclev2.MoveCycleTaskRequest{TaskId: &task, CycleId: &liveCycle}); err != nil {
		t.Fatal(err)
	}
	if _, err := cycles.StartCycle(ctxAs(roleOwnerID), &flowcyclev2.StartCycleRequest{Id: liveCycle}); err != nil {
		t.Fatal(err)
	}
	code, body := f.cycleCall(t, roleOwnerID, http.MethodPost, fmt.Sprintf("/flow/cycle/v2/cycles/%d/complete", liveCycle),
		fmt.Sprintf(`{"decisions":[{"task_id":"%d","decision":"move","to_cycle_id":"%d"}]}`, task, binCycle))
	if code != http.StatusBadRequest {
		t.Errorf("completing a cycle into the recycled project = %d %s, want 400", code, body)
	}
	if total, _ := f.projectTasks(t); total != 1 {
		t.Errorf("the recycled project holds %d tasks, want 1", total)
	}
}

func TestRecycledProjectCanStillBeReadEditedRestoredAndPurged(t *testing.T) {
	f := newRoleFixture(t)
	parent, archived := f.newTask(t), f.newTask(t)
	f.archiveTask(t, archived)
	f.recycleProject(t)
	v2 := api.NewTaskAPIV2(f.service)
	member := ctxAs(roleMemberID)

	project, err := f.projAPI.GetProject(member, &projectv2.GetProjectRequest{Id: f.projID})
	if err != nil || project.Project.GetArchivedAt() == "" || project.Project.GetPurgeAt() == "" {
		t.Fatalf("GetProject = %+v, %v, want the bin dates", project.GetProject(), err)
	}
	if _, err := v2.GetTaskDetail(member, &taskv2.GetTaskDetailRequest{Id: parent}); err != nil {
		t.Errorf("read a task: %v", err)
	}
	list, err := v2.ListTasks(member, &taskv2.ListTasksRequest{ProjectId: &f.projID})
	if err != nil || len(list.Tasks) == 0 {
		t.Errorf("list its tasks: %v, %v", list.GetTasks(), err)
	}
	title, done, gone, live := "Edited", domain.TaskStatusDone, true, false
	for name, edit := range map[string]*taskv2.UpdateTaskRequest{
		"rename":                  {Id: parent, Body: &taskv2.UpdateTaskBody{Title: title}},
		"finish":                  {Id: parent, Body: &taskv2.UpdateTaskBody{Status: done}},
		"rename an archived task": {Id: archived, Body: &taskv2.UpdateTaskBody{Title: title}},
		"keep a task unarchived":  {Id: parent, Body: &taskv2.UpdateTaskBody{Archived: &live}},
	} {
		if _, err := v2.UpdateTask(member, edit); err != nil {
			t.Errorf("%s: %v", name, err)
		}
	}
	if _, err := v2.UpdateTask(member, &taskv2.UpdateTaskRequest{Id: parent, Body: &taskv2.UpdateTaskBody{Archived: &gone}}); err != nil {
		t.Errorf("archive a task: %v", err)
	}

	if _, err := f.projAPI.RestoreProject(member, &projectv2.RestoreProjectRequest{Id: f.projID}); err == nil {
		t.Error("a member restored the project")
	}
	if _, err := f.projAPI.RestoreProject(ctxAs(roleManagerID), &projectv2.RestoreProjectRequest{Id: f.projID}); err != nil {
		t.Fatalf("RestoreProject: %v", err)
	}
	for _, way := range f.waysIn(parent, archived) {
		if err := way.call(ctxAs(roleMemberID)); err != nil {
			t.Errorf("%s after the restore: %v", way.name, err)
		}
	}

	f.recycleProject(t)
	if _, err := f.projAPI.PurgeProject(ctxAs(roleOwnerID), &projectv2.PurgeProjectRequest{Id: f.projID}); err != nil {
		t.Fatalf("PurgeProject: %v", err)
	}
	if total, _ := f.projectTasks(t); total != 0 {
		t.Errorf("%d tasks outlived the purge", total)
	}
}

// The project goes to the recycle bin after the request has checked it and
// before anything is written: the write waits for the archive, then refuses.
func TestNothingIsAddedWhenItsProjectIsRecycledMeanwhile(t *testing.T) {
	for name, pick := range map[string]int{"new task": 0, "restore an archived task": 7, "new cycle": 9} {
		t.Run(name, func(t *testing.T) {
			f := newRoleFixture(t)
			parent, archived := f.newTask(t), f.newTask(t)
			f.archiveTask(t, archived)
			way := f.waysIn(parent, archived)[pick]
			if way.name != name {
				t.Fatalf("picked %q", way.name)
			}

			tx, err := testutil.OpenDB(t).Begin()
			if err != nil {
				t.Fatal(err)
			}
			defer tx.Rollback() //nolint:errcheck // a no-op after the commit
			if _, err := tx.Exec("UPDATE flow_projects SET archived_at = NOW() WHERE id = ?", f.projID); err != nil {
				t.Fatal(err)
			}
			answer := make(chan error, 1)
			go func() { answer <- way.call(ctxAs(roleMemberID)) }()
			select {
			case err := <-answer:
				t.Fatalf("answered before the archive was settled: %v", err)
			case <-time.After(2 * time.Second):
			}
			if err := tx.Commit(); err != nil {
				t.Fatal(err)
			}

			var public *onekiterrors.PublicError
			if err := <-answer; !errors.As(err, &public) || public.PublicMessage() != way.want {
				t.Errorf("%v, want %q", err, way.want)
			}
			if total, gone := f.projectTasks(t); total != 2 || gone != 1 {
				t.Errorf("the project holds %d tasks, %d archived, want 2 and 1", total, gone)
			}
			if n := f.projectCycles(t); n != 0 {
				t.Errorf("the project holds %d cycles, want none", n)
			}
		})
	}
}
