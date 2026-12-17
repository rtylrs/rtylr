package main

import (
	"encoding/json"
	"fmt"
	stdhttp "net/http"
	"net/http/httptest"
	"strconv"
	"strings"
	"testing"
	"time"

	"github.com/golang-jwt/jwt/v5"
)

const caretOtherBusiness int64 = 991362

// signInAsMember continues as a new member of the business who may create work.
func (c *caretRoutes) signInAsMember() {
	c.t.Helper()
	exec := func(query string, args ...any) int64 {
		c.t.Helper()
		res, err := c.db.Exec(query, args...)
		if err != nil {
			c.t.Fatalf("seed %q: %v", query, err)
		}
		id, _ := res.LastInsertId()
		return id
	}
	email := fmt.Sprintf("caret-member-%d@example.test", time.Now().UnixNano())
	userID := exec(`INSERT INTO users (full_name, email, password_hash, business_id) VALUES ('Caret Member', ?, 'hash', ?)`, email, caretTaskBusiness)
	c.t.Cleanup(func() {
		for _, query := range []string{
			"DELETE s FROM authorization_role_assignment_scopes s JOIN authorization_role_assignments a ON a.id = s.assignment_id WHERE a.user_id = ?",
			"DELETE FROM authorization_role_assignments WHERE user_id = ?",
			"DELETE FROM authorization_license_assignments WHERE user_id = ?",
			"DELETE FROM authorization_business_members WHERE user_id = ?",
			"DELETE FROM user_provisioning_states WHERE user_id = ?",
			"DELETE FROM users WHERE id = ?",
		} {
			if _, err := c.db.Exec(query, userID); err != nil {
				c.t.Errorf("cleanup %q: %v", query, err)
			}
		}
	})
	exec(`INSERT INTO authorization_business_members (business_id, user_id, member_type, status) VALUES (?, ?, 'member', 'active')`, caretTaskBusiness, userID)
	exec(`INSERT INTO user_provisioning_states (user_id, business_id, mode, state, email_verified, password_change_required, mfa_required, mfa_enrolled) VALUES (?, ?, 'invitation', 'active', TRUE, FALSE, FALSE, FALSE)`, userID, caretTaskBusiness)
	exec(`INSERT INTO authorization_license_assignments (business_id, user_id, app_id, source, status) VALUES (?, ?, 'flow', 'explicit', 'active')`, caretTaskBusiness, userID)
	assignment := exec(`INSERT INTO authorization_role_assignments (business_id, user_id, app_id, role_id, source, status, is_primary)
		SELECT ?, ?, 'flow', id, 'explicit', 'active', TRUE FROM authorization_roles WHERE business_id = 0 AND role_key = 'flow.contributor'`, caretTaskBusiness, userID)
	exec(`INSERT INTO authorization_role_assignment_scopes (assignment_id, scope_type, scope_id) VALUES (?, 'flow_project', '1')`, assignment)
	c.signIn(userID, email, caretTaskBusiness)
}

// joinOtherBusiness makes the person the admin of a second business too.
func (c *caretRoutes) joinOtherBusiness() {
	c.t.Helper()
	label := fmt.Sprintf("caret-other-%d", caretOtherBusiness)
	for _, stmt := range []struct {
		query string
		args  []any
	}{
		{`INSERT INTO businesses (id, name, slug, owner_id) VALUES (?, ?, ?, ?)`, []any{caretOtherBusiness, label, label, c.userID}},
		{`INSERT INTO authorization_business_members (business_id, user_id, member_type, status) VALUES (?, ?, 'admin', 'active')`, []any{caretOtherBusiness, c.userID}},
		{`INSERT INTO subscriptions (business_id, plan_id, status) SELECT ?, id, 'active' FROM plans WHERE slug = 'scale' LIMIT 1`, []any{caretOtherBusiness}},
	} {
		if _, err := c.db.Exec(stmt.query, stmt.args...); err != nil {
			c.t.Fatalf("seed %q: %v", stmt.query, err)
		}
	}
	c.t.Cleanup(func() { c.clean(caretOtherBusiness) })
}

func (c *caretRoutes) signIn(userID int64, email string, businessID int64) {
	c.t.Helper()
	token, err := jwt.NewWithClaims(jwt.SigningMethodHS256, jwt.MapClaims{
		"user_id": userID, "business_id": businessID, "email": email, "iss": "onion-platform",
		"exp": time.Now().Add(time.Hour).Unix(), "iat": time.Now().Unix(),
	}).SignedString([]byte(caretTaskSecret))
	if err != nil {
		c.t.Fatalf("sign token: %v", err)
	}
	c.token, c.userID, c.businessID = token, userID, businessID
}

func (c *caretRoutes) read(path string, out any) {
	c.t.Helper()
	req := httptest.NewRequest(stdhttp.MethodGet, path, nil)
	req.AddCookie(&stdhttp.Cookie{Name: "token", Value: c.token})
	req.Header.Set("Authorization", "Bearer "+c.token)
	req.Header.Set("X-Business-Id", strconv.FormatInt(c.businessID, 10))
	rec := httptest.NewRecorder()
	c.handler.ServeHTTP(rec, req)
	if err := json.Unmarshal(rec.Body.Bytes(), out); err != nil || rec.Code != stdhttp.StatusOK {
		c.t.Fatalf("GET %s = %d %s", path, rec.Code, rec.Body)
	}
}

// myTasks is the list the My tasks page asks for.
func (c *caretRoutes) myTasks() []string {
	c.t.Helper()
	var out struct {
		Tasks []struct {
			Title string `json:"title"`
		} `json:"tasks"`
	}
	c.read("/flow/task/v2/tasks/my?page=1&limit=50", &out)
	titles := make([]string, 0, len(out.Tasks))
	for _, task := range out.Tasks {
		titles = append(titles, task.Title)
	}
	return titles
}

// chat is the conversation as it reads after a reload.
func (c *caretRoutes) chat() []string {
	c.t.Helper()
	var out struct {
		Messages []struct {
			Role    string `json:"role"`
			Content string `json:"content"`
		} `json:"messages"`
	}
	c.read("/hub/memory/v1/chats/"+c.sessionID+"/messages", &out)
	messages := make([]string, 0, len(out.Messages))
	for _, message := range out.Messages {
		messages = append(messages, message.Role+": "+message.Content)
	}
	return messages
}

// A task without a project shows up where the person was told it would: in
// the list their My tasks page asks for, and in no one else's.
func TestCaretTaskWithoutAProjectIsInMyTasks(t *testing.T) {
	for _, role := range []string{"owner", "member"} {
		t.Run(role, func(t *testing.T) {
			c := newCaretRoutes(t)
			owner := *c
			if role == "member" {
				c.signInAsMember()
			} else {
				c.joinOtherBusiness()
			}
			got := c.createTask(map[string]any{"title": "Call the plumber"})
			if !got.Executed {
				t.Fatalf("decision = %+v", got)
			}
			if titles := c.myTasks(); len(titles) != 1 || titles[0] != "Call the plumber" {
				t.Errorf("My tasks = %q", titles)
			}
			if n := caretCount(t, c.db, "SELECT COUNT(*) FROM flow_notifications WHERE user_id = ?", c.userID); n != 0 {
				t.Errorf("%d notifications for a task they gave themselves", n)
			}
			if role == "member" {
				if titles := owner.myTasks(); len(titles) != 0 {
					t.Errorf("the owner's My tasks = %q", titles)
				}
				return
			}
			c.signIn(c.userID, "", caretOtherBusiness)
			if titles := c.myTasks(); len(titles) != 0 {
				t.Errorf("My tasks in the other business = %q", titles)
			}
		})
	}
}

// With a project and no assignee the task stays unassigned, and the prompt
// says so.
func TestCaretTaskInAProjectStaysUnassigned(t *testing.T) {
	c := newCaretRoutes(t)
	id := c.createProject("Shop fitting")
	proposal, text := c.propose(map[string]any{"title": "Order the shelves", "project_id": id})
	if proposal == nil || !strings.Contains(proposal.Preview, "unassigned") {
		t.Fatalf("proposal = %+v, reply %q", proposal, text)
	}
	if got := c.decide(proposal, "approve"); !got.Executed {
		t.Fatalf("decision = %+v", got)
	}
	if n := caretCount(t, c.db, "SELECT COUNT(*) FROM flow_tasks WHERE project_id = ? AND assignee_id IS NULL", id); n != 1 {
		t.Errorf("%d unassigned tasks in the project, want 1", n)
	}
}

// The prompt and the task come from the same values, however the model wraps
// them.
func TestCaretPromptShowsTheTaskThatRuns(t *testing.T) {
	c := newCaretRoutes(t)
	id := c.createProject("Shop fitting")
	long := strings.Repeat("Measure the counter and ", 8) + "stop"
	plain := map[string]any{"title": long, "project_id": id, "assignee_id": "me", "due_date": "2027-01-31", "priority": "high"}
	wrapped := map[string]any{"input": map[string]any{"title": long, "projectId": id, "assigneeId": "me", "dueDate": "2027-01-31", "priority": "high"}}
	var previews []string
	for _, input := range []map[string]any{plain, wrapped} {
		proposal, text := c.propose(input)
		if proposal == nil {
			t.Fatalf("not offered: %s", text)
		}
		previews = append(previews, proposal.Preview)
		for _, want := range []string{`"Measure the counter and `, `..."`, `"Shop fitting"`, "assigned to you", "2027-01-31", "high priority"} {
			if !strings.Contains(proposal.Preview, want) {
				t.Errorf("prompt %q lacks %s", proposal.Preview, want)
			}
		}
		if strings.Contains(proposal.Preview, "stop") {
			t.Errorf("prompt shows the whole long title: %q", proposal.Preview)
		}
		if got := c.decide(proposal, "approve"); !got.Executed {
			t.Fatalf("decision = %+v", got)
		}
	}
	if previews[0] != previews[1] {
		t.Errorf("prompts differ:\n%s\n%s", previews[0], previews[1])
	}
	if n := caretCount(t, c.db, `SELECT COUNT(*) FROM flow_tasks WHERE project_id = ? AND title = ? AND assignee_id = ? AND DATE(due_date) = '2027-01-31' AND priority = 'high'`, id, long, c.userID); n != 2 {
		t.Errorf("%d tasks as shown, want 2", n)
	}
}

// The chat keeps what became of a proposal, in one sentence, with the reason
// the person was given.
func TestCaretChatKeepsWhatBecameOfAProposal(t *testing.T) {
	c := newCaretRoutes(t)
	last := func() string {
		messages := c.chat()
		return messages[len(messages)-1]
	}

	proposal, _ := c.propose(map[string]any{"title": "Call the plumber"})
	if proposal == nil {
		t.Fatal("not offered")
	}
	c.decide(proposal, "approve")
	if got, want := last(), `assistant: Done: create the task "Call the plumber" in My tasks, assigned to you.`; got != want {
		t.Errorf("finished:\n got %s\nwant %s", got, want)
	}

	proposal, _ = c.propose(map[string]any{"input": map[string]any{"title": "Call the plumber"}})
	if got := c.decide(proposal, "deny"); got.Status != "denied" {
		t.Errorf("deny = %+v", got)
	}
	if got, want := last(), `assistant: Skipped at your request: create the task "Call the plumber" in My tasks, assigned to you. No changes were made.`; got != want {
		t.Errorf("skipped:\n got %s\nwant %s", got, want)
	}

	// The project goes away between the prompt and the answer.
	id := c.createProject("Shop fitting")
	proposal, _ = c.propose(map[string]any{"title": "Order the shelves", "project_id": id})
	if _, err := c.db.Exec("UPDATE flow_projects SET business_id = ?, owner_id = 0, created_by = 0 WHERE id = ?", caretOtherBusiness, id); err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() {
		for _, query := range []string{"DELETE FROM flow_project_members WHERE project_id = ?", "DELETE FROM flow_statuses WHERE project_id = ?", "DELETE FROM flow_project_columns WHERE project_id = ?", "DELETE FROM flow_projects WHERE id = ?"} {
			if _, err := c.db.Exec(query, id); err != nil {
				t.Errorf("cleanup %q: %v", query, err)
			}
		}
	})
	failed := c.decide(proposal, "approve")
	if failed.Executed {
		t.Fatal("created a task in a project of another business")
	}
	if got, want := last(), `assistant: Not done: create the task "Order the shelves" in the project "Shop fitting", unassigned. `+failed.Message; got != want {
		t.Errorf("failed:\n got %s\nwant %s", got, want)
	}
}

// A task for someone else names them before the person allows it. Someone who is
// not in this business is refused, not offered.
func TestCaretPromptNamesTheColleague(t *testing.T) {
	c := newCaretRoutes(t)
	owner := c.userID
	c.joinOtherBusiness()
	c.signInAsMember()
	colleague := c.userID

	c.signIn(owner, "", caretTaskBusiness)
	id := c.createProject("Shop fitting")
	proposal, text := c.propose(map[string]any{"title": "Order the shelves", "project_id": id, "assignee_id": colleague})
	if proposal == nil || !strings.Contains(proposal.Preview, `assigned to "Caret Member"`) {
		t.Fatalf("proposal = %+v, reply %q", proposal, text)
	}
	if got := c.decide(proposal, "approve"); !got.Executed {
		t.Fatalf("decision = %+v", got)
	}
	if n := caretCount(t, c.db, "SELECT COUNT(*) FROM flow_tasks WHERE project_id = ? AND assignee_id = ?", id, colleague); n != 1 {
		t.Errorf("%d tasks for the colleague, want 1", n)
	}

	c.signIn(owner, "", caretOtherBusiness)
	proposal, text = c.propose(map[string]any{"title": "Order the shelves", "assignee_id": colleague})
	if proposal != nil || !strings.Contains(text, "That assignee was not found in this business") {
		t.Errorf("proposal = %+v, reply %q", proposal, text)
	}
}

// Quote marks in a title or a name are shown, and shown as part of it.
func TestCaretPromptKeepsQuoteMarksInsideTheText(t *testing.T) {
	c := newCaretRoutes(t)
	owner := c.userID
	c.signInAsMember()
	colleague := c.userID
	if _, err := c.db.Exec("UPDATE users SET full_name = ? WHERE id = ?", `Rana "Rue" \ K`, colleague); err != nil {
		t.Fatal(err)
	}
	c.signIn(owner, "", caretTaskBusiness)

	id := c.createProject(`The "Corner" \ shop`)
	for _, tc := range []struct {
		input map[string]any
		want  string
	}{
		{map[string]any{"title": `Order the 12" pipe`}, `create the task «Order the 12" pipe» in My tasks, assigned to you`},
		{map[string]any{"title": `Sort C:\plans`}, `create the task "Sort C:\plans" in My tasks, assigned to you`},
		{
			map[string]any{"title": `Paint the "Old Town" sign \`, "project_id": id, "assignee_id": colleague, "description": `Two coats of "sand" \ matte`},
			`create the task «Paint the "Old Town" sign \» in the project «The "Corner" \ shop», assigned to «Rana "Rue" \ K», with the description «Two coats of "sand" \ matte»`,
		},
	} {
		proposal, text := c.propose(tc.input)
		if proposal == nil {
			t.Fatalf("%v: not offered: %s", tc.input, text)
		}
		if want := "I am about to " + tc.want + ". Confirm before I make any changes."; proposal.Preview != want {
			t.Errorf("prompt:\n got %s\nwant %s", proposal.Preview, want)
		}
	}

	// Every other write is worded from its fields.
	proposal, text := c.proposeTool("crm.create_customer", map[string]any{"name": `Ann "Nan" \ Lee`, "notes": `Wants a 12" cake`})
	if proposal == nil {
		t.Fatalf("not offered: %s", text)
	}
	if want := `I am about to create a customer: name «Ann "Nan" \ Lee», notes «Wants a 12" cake». Confirm before I make any changes.`; proposal.Preview != want {
		t.Errorf("prompt:\n got %s\nwant %s", proposal.Preview, want)
	}
}
