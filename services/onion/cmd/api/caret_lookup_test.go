package main

import (
	"fmt"
	"slices"
	"strconv"
	"testing"
)

// lookUp has the model make every call in one reply and returns the results in
// the same order.
func (c *caretRoutes) lookUp(name string, inputs ...map[string]any) []caretEvent {
	c.t.Helper()
	var reply string
	for _, input := range inputs {
		reply += caretMarker(name, input)
	}
	c.after = "Here is what I found."
	defer func() { c.after = "" }()
	events := c.ask(reply)
	var results []caretEvent
	for _, event := range events {
		if event.Type == "tool_result" {
			results = append(results, event)
		}
	}
	if len(results) != len(inputs) {
		c.t.Fatalf("%d results for %d calls: %+v", len(results), len(inputs), events)
	}
	return results
}

func caretTitles(output map[string]any) []string {
	tasks, _ := output["tasks"].([]any)
	titles := []string{}
	for _, task := range tasks {
		row, _ := task.(map[string]any)
		title, _ := row["title"].(string)
		titles = append(titles, title)
	}
	return titles
}

// addTasks creates tasks as the signed-in person, through the New task route.
func (c *caretRoutes) addTasks(projectID, assigneeID int64, titles ...string) []int64 {
	c.t.Helper()
	ids := make([]int64, 0, len(titles))
	for _, title := range titles {
		body := map[string]any{"title": title, "project_id": strconv.FormatInt(projectID, 10)}
		if assigneeID != 0 {
			body["assignee_id"] = strconv.FormatInt(assigneeID, 10)
		}
		if rec := c.post("/flow/task/v2/tasks", body); rec.Code >= 300 {
			c.t.Fatalf("create task %q = %d %s", title, rec.Code, rec.Body)
		}
		var id int64
		if err := c.db.QueryRow("SELECT MAX(id) FROM flow_tasks WHERE business_id = ? AND title = ?", c.businessID, title).Scan(&id); err != nil {
			c.t.Fatal(err)
		}
		ids = append(ids, id)
	}
	return ids
}

func (c *caretRoutes) update(query string, args ...any) {
	c.t.Helper()
	if _, err := c.db.Exec(query, args...); err != nil {
		c.t.Fatalf("%s: %v", query, err)
	}
}

// What the model asks a lookup for reaches it, however the model wraps it.
func TestCaretLookupKeepsItsValuesInAnyWrapper(t *testing.T) {
	c := newCaretRoutes(t)
	id := c.createProject("Shop fitting")
	c.addTasks(id, c.userID, "Mine, open", "Mine, done")
	c.addTasks(id, 0, "Nobody's")
	c.update("UPDATE flow_tasks SET status = 'done' WHERE business_id = ? AND title = 'Mine, done'", c.businessID)

	names := []string{"none", "input", "fields", "data", "payload", "record", "input twice"}
	inputs := make([]map[string]any, 0, len(names))
	for i, name := range names {
		// A different limit each time, because the same call is made only once.
		values := map[string]any{"assigneeId": "me", "active_only": true, "limit": 11 + i}
		switch name {
		case "none":
			inputs = append(inputs, values)
		case "input twice":
			inputs = append(inputs, map[string]any{"input": map[string]any{"input": values}})
		default:
			inputs = append(inputs, map[string]any{name: values})
		}
	}
	for i, got := range c.lookUp("flow.list_tasks", inputs...) {
		if titles := caretTitles(got.Output); !slices.Equal(titles, []string{"Mine, open"}) || got.Output["page_size"] != float64(11+i) {
			t.Errorf("wrapped in %s: tasks = %q, filters = %v, page size = %v", names[i], titles, got.Output["filters"], got.Output["page_size"])
		}
	}

	pages := c.lookUp("flow.list_tasks",
		map[string]any{"input": map[string]any{"project_id": id, "limit": 1, "page": 1}},
		map[string]any{"input": map[string]any{"project_id": id, "limit": 1, "page": 2}})
	if first, second := caretTitles(pages[0].Output), caretTitles(pages[1].Output); len(second) != 1 || slices.Equal(first, second) {
		t.Errorf("page 1 = %q, page 2 = %q", first, second)
	}
}

// "My open tasks" is what My tasks shows, and the count does not depend on the
// page that was read.
func TestCaretCountsMyOpenTasksLikeMyTasks(t *testing.T) {
	for _, role := range []string{"owner", "member"} {
		t.Run(role, func(t *testing.T) {
			c := newCaretRoutes(t)
			id := c.createProject("Shop fitting")
			if role == "member" {
				c.signInAsMember()
				c.update("INSERT INTO flow_project_members (project_id, user_id, role) VALUES (?, ?, 'member')", id, c.userID)
			} else {
				c.joinOtherBusiness()
				bin := c.createProject("Old shop")
				c.addTasks(bin, c.userID, "In the recycle bin")
				c.update("UPDATE flow_projects SET archived_at = NOW(), status = 'archived' WHERE id = ?", bin)
			}
			open := []string{"Open 1", "Open 2", "Open 3"}
			c.addTasks(id, c.userID, open...)
			c.addTasks(id, c.userID, "Archived 1", "Archived 2")
			c.update("UPDATE flow_tasks SET archived = TRUE WHERE business_id = ? AND title LIKE 'Archived %'", c.businessID)

			got := c.lookUp("flow.list_tasks",
				map[string]any{"assignee_id": "me", "active_only": true},
				map[string]any{"assignee_id": "me", "active_only": true, "limit": 1},
				map[string]any{"assignee_id": "me", "status": "todo"},
				map[string]any{"assignee_id": "me"})
			for i, titles := range [][]string{open, open[:1], open} {
				if got := caretTitles(got[i].Output); !slices.Equal(got, titles) {
					t.Errorf("call %d: tasks = %q, want %q", i, got, titles)
				}
				if total := got[i].Output["total"]; total != 3.0 {
					t.Errorf("call %d: total = %v, want 3", i, total)
				}
			}
			if want := "Found 3 tasks, 1 shown."; len(got[1].Summary) < len(want) || got[1].Summary[:len(want)] != want {
				t.Errorf("summary of a short page = %q, want %q", got[1].Summary, want)
			}
			// Without "open" the archived ones are in the list, marked as such.
			if total := got[3].Output["total"]; total != 5.0 {
				t.Errorf("all of mine: total = %v, want 5", total)
			}
			tasks, _ := got[3].Output["tasks"].([]any)
			for _, task := range tasks {
				row := task.(map[string]any)
				if title := row["title"].(string); row["archived"] != (title[:4] == "Arch") {
					t.Errorf("%s: archived = %v", title, row["archived"])
				}
			}

			// The Archive page is built from this list.
			var page struct {
				Tasks []struct {
					Title    string `json:"title"`
					Archived bool   `json:"archived"`
				} `json:"tasks"`
			}
			c.read(fmt.Sprintf("/flow/task/v2/tasks?page=1&limit=100&assignee_id=%d", c.userID), &page)
			archived := 0
			for _, task := range page.Tasks {
				if task.Archived {
					archived++
				}
			}
			if archived != 2 {
				t.Errorf("the Archive page gets %d archived tasks, want 2: %+v", archived, page.Tasks)
			}

			if role == "owner" {
				c.signIn(c.userID, "", caretOtherBusiness)
				other := c.lookUp("flow.list_tasks", map[string]any{"assignee_id": "me", "active_only": true})
				if total := other[0].Output["total"]; total != 0.0 {
					t.Errorf("open tasks in the other business = %v, want 0", total)
				}
			}
		})
	}
}
