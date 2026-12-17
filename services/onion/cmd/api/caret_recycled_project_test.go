package main

import (
	stdhttp "net/http"
	"strconv"
	"strings"
	"testing"
)

const binRefusesNewTasks = "This project is in the recycle bin. Restore it to add tasks."

// recycle puts a project in the recycle bin, through the route Settings calls.
func (c *caretRoutes) recycle(projectID int64) {
	c.t.Helper()
	if rec := c.send(stdhttp.MethodDelete, "/flow/project/v2/projects/"+strconv.FormatInt(projectID, 10), nil); rec.Code != stdhttp.StatusOK {
		c.t.Fatalf("recycle project = %d %s", rec.Code, rec.Body)
	}
}

func (c *caretRoutes) tasksIn(projectID int64) int {
	c.t.Helper()
	return caretCount(c.t, c.db, "SELECT COUNT(*) FROM flow_tasks WHERE project_id = ?", projectID)
}

// The assistant says that a project is in the recycle bin instead of asking,
// and also when it went there between the question and Allow.
func TestCaretAddsNoTaskToARecycledProject(t *testing.T) {
	for _, role := range []string{"owner", "member"} {
		t.Run(role, func(t *testing.T) {
			c := newCaretRoutes(t)
			owner, ownerToken := c.userID, c.token
			id := c.createProject("Old shop")
			if role == "member" {
				c.signInAsMember()
				c.update("INSERT INTO flow_project_members (project_id, user_id, role) VALUES (?, ?, 'member')", id, c.userID)
			}
			input := map[string]any{"title": "Too late", "project_id": id}
			proposal, text := c.propose(input)
			if proposal == nil {
				t.Fatalf("a live project was refused: %s", text)
			}

			member, memberToken := c.userID, c.token
			c.userID, c.token = owner, ownerToken
			c.recycle(id)
			c.userID, c.token = member, memberToken

			if got := c.decide(proposal, "approve"); got.Executed || !strings.Contains(got.Message, binRefusesNewTasks) {
				t.Errorf("allowed after the project was recycled: %+v", got)
			}
			again, text := c.propose(input)
			if again != nil || !strings.Contains(text, binRefusesNewTasks) {
				t.Errorf("offered %+v, reply %q, want the reason", again, text)
			}
			rec := c.post("/flow/task/v2/tasks", map[string]any{"title": "From the page", "project_id": strconv.FormatInt(id, 10)})
			if rec.Code != stdhttp.StatusConflict || !strings.Contains(rec.Body.String(), binRefusesNewTasks) {
				t.Errorf("New task = %d %s, want 409 with the reason", rec.Code, rec.Body)
			}
			if n := c.tasksIn(id); n != 0 {
				t.Errorf("the recycled project holds %d tasks", n)
			}
		})
	}
}

// From another business the project does not exist, recycled or not.
func TestRecycledProjectIsNotNamedToAnotherBusiness(t *testing.T) {
	c := newCaretRoutes(t)
	c.joinOtherBusiness()
	id := c.createProject("Old shop")
	c.recycle(id)

	c.signIn(c.userID, "", caretOtherBusiness)
	rec := c.post("/flow/task/v2/tasks", map[string]any{"title": "Elsewhere", "project_id": strconv.FormatInt(id, 10)})
	if rec.Code != stdhttp.StatusForbidden || strings.Contains(rec.Body.String(), "recycle bin") {
		t.Errorf("another business's project = %d %s, want a plain 403", rec.Code, rec.Body)
	}
	rec = c.post("/flow/cycle/v2/cycles", map[string]any{"name": "Elsewhere", "project_id": strconv.FormatInt(id, 10), "start_date": "2027-01-04", "end_date": "2027-01-15"})
	if rec.Code != stdhttp.StatusForbidden || strings.Contains(rec.Body.String(), "recycle bin") {
		t.Errorf("New cycle in another business's project = %d %s, want a plain 403", rec.Code, rec.Body)
	}
	if _, text := c.propose(map[string]any{"title": "Elsewhere", "project_id": id}); strings.Contains(text, "recycle bin") {
		t.Errorf("the assistant told another business about the bin: %s", text)
	}
	live := c.createProject("Open shop")
	if got := c.createTask(map[string]any{"title": "Here", "project_id": live}); !got.Executed {
		t.Errorf("a live project of this business: %+v", got)
	}
}
