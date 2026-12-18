package application

import (
	"context"
	"database/sql"
	"reflect"
	"sort"
	"testing"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
)

// v2OtherBusiness is a second tenant the same person works in.
const v2OtherBusiness = int64(5202)

// visibleWork is what the caller sees on the screens that span projects, by
// title: the task list behind Calendar, Triage and the Archive page, My tasks,
// and the Milestones page.
type visibleWork struct {
	Tasks, MyTasks, Milestones []string
}

func readVisibleWork(ctx context.Context, t *testing.T, svc *Service, businessID int64) visibleWork {
	t.Helper()
	titles := func(tasks []domain.Task, total int64) []string {
		if int64(len(tasks)) != total {
			t.Errorf("%d tasks listed but total says %d", len(tasks), total)
		}
		out := make([]string, 0, len(tasks))
		for _, task := range tasks {
			out = append(out, task.Title)
		}
		sort.Strings(out)
		return out
	}
	tasks, total, err := svc.ListTasksV2(ctx, v2UserA, businessID, domain.ListTasksFilter{Limit: 100})
	if err != nil {
		t.Fatalf("ListTasksV2: %v", err)
	}
	mine, mineTotal, err := svc.GetMyTasksForBusiness(ctx, v2UserA, businessID, 1, 100)
	if err != nil {
		t.Fatalf("GetMyTasksForBusiness: %v", err)
	}
	return visibleWork{
		Tasks: titles(tasks, total), MyTasks: titles(mine, mineTotal),
		Milestones: milestoneNames(ctx, t, svc, businessID, nil),
	}
}

func milestoneNames(ctx context.Context, t *testing.T, svc *Service, businessID int64, projectID *int64) []string {
	t.Helper()
	milestones, _, err := svc.ListMilestonesV2(ctx, businessID, projectID, v2UserA, 100, 0)
	if err != nil {
		t.Fatalf("ListMilestonesV2: %v", err)
	}
	names := make([]string, 0, len(milestones))
	for _, milestone := range milestones {
		names = append(names, milestone.Name)
	}
	sort.Strings(names)
	return names
}

func dropBusinessWork(ctx context.Context, t *testing.T, db *sql.DB, businessID int64) {
	t.Helper()
	for _, stmt := range []string{
		"DELETE act FROM flow_task_activity act JOIN flow_tasks t ON t.id = act.task_id WHERE t.business_id = ?",
		"DELETE FROM flow_milestones WHERE business_id = ?",
		"DELETE FROM flow_tasks WHERE business_id = ?",
		"DELETE pm FROM flow_project_members pm JOIN flow_projects p ON p.id = pm.project_id WHERE p.business_id = ?",
		"DELETE FROM flow_statuses WHERE business_id = ?",
		"DELETE FROM flow_projects WHERE business_id = ?",
	} {
		if _, err := db.ExecContext(ctx, stmt, businessID); err != nil {
			t.Fatalf("cleanup of business %d: %v", businessID, err)
		}
	}
}

// projectWithWork creates a project holding an open task assigned to v2UserA, a
// task archived on its own and a milestone, each named after the project.
func projectWithWork(ctx context.Context, t *testing.T, svc *Service, businessID int64, name string) int64 {
	t.Helper()
	project, err := svc.CreateProject(ctx, domain.ProjectInput{
		BusinessID: businessID, OwnerID: v2UserA, CreatedBy: v2UserA, Name: name, Icon: "x", Color: "#64C5B9",
	})
	if err != nil {
		t.Fatalf("CreateProject(%s): %v", name, err)
	}
	assignee := v2UserA
	for _, title := range []string{name + " open", name + " archived"} {
		task, taskErr := svc.CreateTask(ctx, domain.TaskInput{
			ProjectID: project.ID, BusinessID: businessID, OwnerID: v2UserA, ReporterID: v2UserA, Title: title, AssigneeID: &assignee,
		})
		if taskErr != nil {
			t.Fatalf("CreateTask(%s): %v", title, taskErr)
		}
		if title == name+" archived" {
			archived := true
			if updateErr := svc.UpdateTask(ctx, domain.UpdateTaskInput{ID: task.ID, BusinessID: businessID, Archived: &archived}, v2UserA); updateErr != nil {
				t.Fatalf("archive %s: %v", title, updateErr)
			}
		}
	}
	if _, err := svc.CreateMilestoneV2(ctx, businessID, project.ID, name+" milestone", "", "2026-12-23"); err != nil {
		t.Fatalf("CreateMilestoneV2(%s): %v", name, err)
	}
	return project.ID
}

func TestArchivedProjectTakesItsWorkOffTheBusinessWideLists(t *testing.T) {
	svc, _, db := v2Svc(t)
	// The real cache, so a My tasks page cached before the archive is caught.
	ctx := initCache(t)
	dropBusinessWork(ctx, t, db, v2OtherBusiness)
	t.Cleanup(func() { dropBusinessWork(ctx, t, db, v2OtherBusiness) })

	binned := projectWithWork(ctx, t, svc, v2Business, "binned")
	projectWithWork(ctx, t, svc, v2Business, "kept")
	projectWithWork(ctx, t, svc, v2OtherBusiness, "elsewhere")
	before := readVisibleWork(ctx, t, svc, v2Business)
	elsewhere := readVisibleWork(ctx, t, svc, v2OtherBusiness)
	if want := []string{"binned archived", "binned open", "kept archived", "kept open"}; !reflect.DeepEqual(before.Tasks, want) {
		t.Fatalf("tasks before the archive = %q, want %q", before.Tasks, want)
	}

	check := func(step string, businessID int64, want visibleWork) {
		t.Helper()
		if got := readVisibleWork(ctx, t, svc, businessID); !reflect.DeepEqual(got, want) {
			t.Errorf("%s: business %d sees %+v, want %+v", step, businessID, got, want)
		}
	}

	// Another business cannot take the project off anyone's lists.
	if err := svc.DeleteProject(ctx, binned, v2OtherBusiness); err != nil {
		t.Fatalf("DeleteProject from another business: %v", err)
	}
	check("archive from another business", v2Business, before)

	if err := svc.DeleteProject(ctx, binned, v2Business); err != nil {
		t.Fatalf("DeleteProject: %v", err)
	}
	check("after the archive", v2Business, visibleWork{
		// The Archive page reads this list, so a task archived on its own stays.
		Tasks:      []string{"binned archived", "kept archived", "kept open"},
		MyTasks:    without(before.MyTasks, "binned archived", "binned open"),
		Milestones: []string{"kept milestone"},
	})
	check("after the archive", v2OtherBusiness, elsewhere)

	// Asking for the project itself still returns its work.
	rows, total, err := svc.ListTasksV2(ctx, v2UserA, v2Business, domain.ListTasksFilter{ProjectID: binned, Limit: 100})
	if err != nil || total != 2 || len(rows) != 2 {
		t.Errorf("archived project's own tasks = %d of %d (%v), want 2", len(rows), total, err)
	}
	if got := milestoneNames(ctx, t, svc, v2Business, &binned); !reflect.DeepEqual(got, []string{"binned milestone"}) {
		t.Errorf("archived project's own milestones = %q", got)
	}

	if _, err := svc.RestoreProjectV2(ctx, binned, v2UserA, v2Business); err != nil {
		t.Fatalf("RestoreProjectV2: %v", err)
	}
	check("after the restore", v2Business, before)
	check("after the restore", v2OtherBusiness, elsewhere)
}

func without(all []string, drop ...string) []string {
	out := make([]string, 0, len(all))
	for _, s := range all {
		keep := true
		for _, d := range drop {
			keep = keep && s != d
		}
		if keep {
			out = append(out, s)
		}
	}
	return out
}
