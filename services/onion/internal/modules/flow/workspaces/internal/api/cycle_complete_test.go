package api_test

import (
	"context"
	"encoding/json"
	"fmt"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"

	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/api"
	"github.com/voxire/onion/internal/modules/flow/workspaces/internal/domain"
	"github.com/voxire/onion/internal/testutil"
	flowcyclev1 "github.com/voxire/voxie/gen/go/flow/cycle/v1"
	flowcyclev2 "github.com/voxire/voxie/gen/go/flow/cycle/v2"
)

// cycleCall sends one request through the generated server as userID.
func (f *roleFixture) cycleCall(t *testing.T, userID int64, method, path, body string) (int, string) {
	t.Helper()
	mux := http.NewServeMux()
	if err := flowcyclev2.RegisterCycleServiceServer(api.NewCycleAPIV2(f.svc()), flowcyclev2.WithMux(mux),
		flowcyclev2.WithErrorWriter(api.WriteCycleError)); err != nil {
		t.Fatalf("register cycle service: %v", err)
	}
	res := httptest.NewRecorder()
	mux.ServeHTTP(res, httptest.NewRequest(method, path, strings.NewReader(body)).WithContext(ctxAs(userID)))
	return res.Code, res.Body.String()
}

func (f *roleFixture) planTask(t *testing.T, cycleID int64) int64 {
	t.Helper()
	taskID := f.newTask(t)
	if _, err := api.NewCycleAPIV2(f.svc()).MoveCycleTask(ctxAs(roleMemberID),
		&flowcyclev2.MoveCycleTaskRequest{TaskId: &taskID, CycleId: &cycleID}); err != nil {
		t.Fatalf("MoveCycleTask: %v", err)
	}
	return taskID
}

func assertUndecided(t *testing.T, code int, body string, missing int) {
	t.Helper()
	var got struct {
		Message      string `json:"message"`
		Code         string `json:"code"`
		MissingCount int    `json:"missing_count"`
	}
	if err := json.Unmarshal([]byte(body), &got); err != nil {
		t.Fatalf("refusal body %q: %v", body, err)
	}
	if code != http.StatusConflict || got.Code != "cycle_tasks_undecided" || got.MissingCount != missing {
		t.Fatalf("refusal = %d %s, want 409 cycle_tasks_undecided with %d missing", code, body, missing)
	}
	if !strings.Contains(got.Message, "no decision") {
		t.Fatalf("refusal message = %q, want it to say a decision is missing", got.Message)
	}
}

func TestCompleteCycleRefusalIsReadableOverHTTP(t *testing.T) {
	f := newRoleFixture(t)
	sprint := f.newCycle(t, testutil.BusinessID, f.projID, "Sprint A")
	first := f.planTask(t, sprint)
	second := f.planTask(t, sprint)
	if _, err := api.NewCycleAPIV2(f.svc()).StartCycle(ctxAs(roleMemberID), &flowcyclev2.StartCycleRequest{Id: sprint}); err != nil {
		t.Fatalf("StartCycle: %v", err)
	}
	complete := fmt.Sprintf("/flow/cycle/v2/cycles/%d/complete", sprint)
	one := fmt.Sprintf(`{"decisions":[{"task_id":"%d","decision":"backlog"}]}`, first)
	both := fmt.Sprintf(`{"decisions":[{"task_id":"%d","decision":"backlog"},{"task_id":"%d","decision":"cancel"}]}`, first, second)

	for _, caller := range []int64{roleViewerID, roleStrangerID} {
		if code, body := f.cycleCall(t, caller, http.MethodPost, complete, both); code != http.StatusForbidden {
			t.Fatalf("caller %d: %d %s, want 403", caller, code, body)
		}
	}
	for _, caller := range []int64{roleMemberID, roleManagerID, roleOwnerID} {
		code, body := f.cycleCall(t, caller, http.MethodPost, complete, one)
		assertUndecided(t, code, body, 1)
	}

	// The older entry point carries no decisions: it refuses too, before it
	// writes the other fields of the request.
	code, body := f.cycleCall(t, roleMemberID, http.MethodPut, fmt.Sprintf("/flow/cycle/v2/cycles/%d", sprint),
		`{"name":"Renamed","status":"completed"}`)
	assertUndecided(t, code, body, 2)
	got, err := api.NewCycleAPIV2(f.svc()).GetCycle(ctxAs(roleMemberID), &flowcyclev2.GetCycleRequest{Id: sprint})
	if err != nil || got.Cycle.Name != "Sprint A" || got.Cycle.Status != domain.CycleStatusActive {
		t.Fatalf("after the refusals: %+v, %v", got.GetCycle(), err)
	}

	// A decision the cycle has moved on from is told apart from a malformed one.
	tooMany := `{"decisions":[` + strings.Repeat(`{"task_id":"1","decision":"backlog"},`, domain.MaxCycleDecisions) + `{"task_id":"1","decision":"backlog"}]}`
	if code, body := f.cycleCall(t, roleMemberID, http.MethodPost, complete, tooMany); code != http.StatusBadRequest || !strings.Contains(body, "more than 5000 unfinished tasks") {
		t.Fatalf("too many decisions: %d %.200s", code, body)
	}
	for _, tc := range []struct {
		decision string
		outdated bool
	}{
		{`{"task_id":"999999999","decision":"backlog"}`, true},
		{fmt.Sprintf(`{"task_id":"%d","decision":"move","to_cycle_id":"999999999"}`, second), true},
		{fmt.Sprintf(`{"task_id":"%d","decision":"later"}`, second), false},
	} {
		body := fmt.Sprintf(`{"decisions":[{"task_id":"%d","decision":"backlog"},%s]}`, first, tc.decision)
		code, answer := f.cycleCall(t, roleMemberID, http.MethodPost, complete, body)
		if outdated := strings.Contains(answer, `"cycle_decision_outdated"`); code != http.StatusBadRequest || outdated != tc.outdated {
			t.Fatalf("decision %s: %d %s, want 400 with outdated %t", tc.decision, code, answer, tc.outdated)
		}
	}

	if code, body := f.cycleCall(t, roleMemberID, http.MethodPost, complete, both); code != http.StatusOK {
		t.Fatalf("complete with every decision: %d %s", code, body)
	}
}

func TestListUnfinishedCycleTasksRoles(t *testing.T) {
	f := newRoleFixture(t)
	sprint := f.newCycle(t, testutil.BusinessID, f.projID, "Sprint A")
	task := f.planTask(t, sprint)
	path := fmt.Sprintf("/flow/cycle/v2/cycles/%d/unfinished-tasks?page=1&limit=50", sprint)

	for _, caller := range []int64{roleViewerID, roleMemberID, roleManagerID, roleOwnerID} {
		code, body := f.cycleCall(t, caller, http.MethodGet, path, "")
		if code != http.StatusOK || !strings.Contains(body, fmt.Sprintf(`"task_id":"%d"`, task)) {
			t.Fatalf("caller %d: %d %s, want the task", caller, code, body)
		}
	}
	if code, body := f.cycleCall(t, roleStrangerID, http.MethodGet, path, ""); code != http.StatusForbidden {
		t.Fatalf("stranger: %d %s, want 403", code, body)
	}
	foreign := f.newCycle(t, testutil.BusinessID+7, f.projID, "Foreign")
	code, body := f.cycleCall(t, roleMemberID, http.MethodGet, fmt.Sprintf("/flow/cycle/v2/cycles/%d/unfinished-tasks", foreign), "")
	if code != http.StatusNotFound {
		t.Fatalf("another business: %d %s, want 404", code, body)
	}
}

// v1 writes the status column itself, so it needs its own refusal.
func TestCycleV1UpdateRefusesToStrandUnfinishedTasks(t *testing.T) {
	f := newRoleFixture(t)
	sprint := f.newCycle(t, testutil.BusinessID, f.projID, "Sprint A")
	db := testutil.OpenDB(t)
	// A cycle from before v2 has both a workspace and a project.
	if _, err := db.ExecContext(context.Background(), "UPDATE flow_cycles SET workspace_id = ? WHERE id = ?", f.wsID, sprint); err != nil {
		t.Fatalf("give the cycle a workspace: %v", err)
	}
	task := f.planTask(t, sprint)
	v1 := api.NewCycleAPI(f.svc())

	_, err := v1.UpdateCycle(ctxAs(roleMemberID), &flowcyclev1.UpdateCycleRequest{Id: sprint, Name: "Renamed", Status: "completed"})
	assertErrorContains(t, err, "1 unfinished task has no decision", "v1 UpdateCycle to completed")
	var name, status string
	if err := db.QueryRowContext(context.Background(), "SELECT name, status FROM flow_cycles WHERE id = ?", sprint).Scan(&name, &status); err != nil {
		t.Fatalf("read cycle: %v", err)
	}
	if name != "Sprint A" || status != domain.CycleStatusUpcoming {
		t.Fatalf("cycle after the refusal = %q %q", name, status)
	}

	if err := f.svc().UpdateTaskStatus(context.Background(), domain.UpdateTaskStatusInput{
		ID: task, OwnerID: roleOwnerID, BusinessID: testutil.BusinessID, Status: domain.TaskStatusDone,
	}, roleOwnerID); err != nil {
		t.Fatalf("UpdateTaskStatus: %v", err)
	}
	if _, err := v1.UpdateCycle(ctxAs(roleMemberID), &flowcyclev1.UpdateCycleRequest{Id: sprint, Status: "completed"}); err != nil {
		t.Fatalf("v1 UpdateCycle with everything finished: %v", err)
	}
	if err := db.QueryRowContext(context.Background(), "SELECT name, status FROM flow_cycles WHERE id = ?", sprint).Scan(&name, &status); err != nil {
		t.Fatalf("read cycle: %v", err)
	}
	if name != "Sprint A" || status != domain.CycleStatusCompleted {
		t.Fatalf("cycle after completing = %q %q", name, status)
	}
}
