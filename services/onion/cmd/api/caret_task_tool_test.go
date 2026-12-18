package main

import (
	"bufio"
	"context"
	"database/sql"
	"encoding/json"
	"fmt"
	"io"
	stdhttp "net/http"
	"net/http/httptest"
	"strconv"
	"strings"
	"testing"
	"time"

	platformConfig "github.com/voxire/onion/internal/platform/config"
	"github.com/voxire/onion/internal/platform/database/dbclient"
	"github.com/voxire/onion/internal/platform/utils/jwtutils"
	"github.com/voxire/onion/internal/testutil"
)

const (
	caretTaskBusiness int64 = 991360
	caretTaskSecret         = "caret-task-test-secret-key-32bytes"
	// caretModelFails at the end of an answer breaks the stream off there.
	caretModelFails = "<<the stream breaks off>>"
)

// caretRoutes is the whole API behind its real middleware, with a scripted
// model in place of the provider.
type caretRoutes struct {
	t       *testing.T
	db      *sql.DB
	handler stdhttp.Handler
	token   string
	userID  int64
	reply   string
	// after is what the model says once it has answered with reply; empty
	// repeats reply.
	after string
	// script answers the turns of one reply before reply does, and turns keeps
	// what the model was asked. pieces cuts an answer into that many runes.
	script []string
	turns  []string
	pieces int
	// businessID is the active business and sessionID the chat of the last reply.
	businessID int64
	sessionID  string
}

func newCaretRoutes(t *testing.T) *caretRoutes {
	t.Helper()
	db := testutil.OpenDB(t)
	dbclient.UseForTesting(db)
	c := &caretRoutes{t: t, db: db, businessID: caretTaskBusiness}

	model := httptest.NewServer(stdhttp.HandlerFunc(func(w stdhttp.ResponseWriter, r *stdhttp.Request) {
		w.Header().Set("Content-Type", "text/event-stream")
		request, _ := io.ReadAll(r.Body)
		// A chat is titled in the background, and must not take the next reply.
		text := "A chat"
		if !strings.Contains(string(request), "Write a title for this chat") {
			c.turns = append(c.turns, string(request))
			if len(c.script) > 0 {
				text, c.script = c.script[0], c.script[1:]
			} else {
				text = c.reply
				if c.after != "" {
					c.reply = c.after
				}
			}
		}
		text, fails := strings.CutSuffix(text, caretModelFails)
		runes := []rune(text)
		for len(runes) > 0 {
			n := len(runes)
			if c.pieces > 0 {
				n = min(n, c.pieces)
			}
			chunk, _ := json.Marshal(map[string]any{
				"id": "c1", "object": "chat.completion.chunk", "model": "gpt-4o-mini",
				"choices": []any{map[string]any{"index": 0, "delta": map[string]any{"content": string(runes[:n])}}},
			})
			_, _ = fmt.Fprintf(w, "data: %s\n\n", chunk)
			runes = runes[n:]
		}
		if fails {
			_, _ = fmt.Fprint(w, "data: {\"error\":{\"message\":\"provider overloaded\"}}\n\n")
			return
		}
		_, _ = fmt.Fprint(w, "data: [DONE]\n\n")
	}))
	t.Cleanup(model.Close)

	previous := platformConfig.GlobalConfig
	platformConfig.GlobalConfig = &platformConfig.AppConfig{
		JWTSecret: caretTaskSecret, JWTDuration: time.Hour,
		OpenAIAPIKey: "test", OpenAIBaseURL: model.URL, AIPrimaryProvider: "openai",
	}
	t.Cleanup(func() { platformConfig.GlobalConfig = previous })
	ctx, err := jwtutils.InitializeJWT(context.Background())
	if err != nil {
		t.Fatalf("InitializeJWT: %v", err)
	}
	mux := stdhttp.NewServeMux()
	middlewares := setupRoutes(ctx, mux)
	c.handler = mux
	for i := len(middlewares) - 1; i >= 0; i-- {
		c.handler = middlewares[i](c.handler)
	}
	c.seedOwner()
	return c
}

func (c *caretRoutes) seedOwner() {
	c.t.Helper()
	email := fmt.Sprintf("caret-owner-%d@example.test", time.Now().UnixNano())
	res, err := c.db.Exec(`INSERT INTO users (full_name, email, password_hash, business_id) VALUES ('Caret Owner', ?, 'hash', ?)`, email, caretTaskBusiness)
	if err != nil {
		c.t.Fatalf("seed user: %v", err)
	}
	c.userID, _ = res.LastInsertId()
	for _, stmt := range []struct {
		query string
		args  []any
	}{
		{`INSERT INTO businesses (id, name, slug, owner_id) VALUES (?, 'Caret Cafe', ?, ?) ON DUPLICATE KEY UPDATE owner_id = VALUES(owner_id)`, []any{caretTaskBusiness, email, c.userID}},
		{`INSERT INTO authorization_business_members (business_id, user_id, member_type, status) VALUES (?, ?, 'admin', 'active')`, []any{caretTaskBusiness, c.userID}},
		{`INSERT INTO user_provisioning_states (user_id, business_id, mode, state, email_verified, password_change_required, mfa_required, mfa_enrolled) VALUES (?, ?, 'invitation', 'active', TRUE, FALSE, FALSE, FALSE)`, []any{c.userID, caretTaskBusiness}},
		{`INSERT INTO subscriptions (business_id, plan_id, status) SELECT ?, id, 'active' FROM plans WHERE slug = 'scale' LIMIT 1 ON DUPLICATE KEY UPDATE status = 'active'`, []any{caretTaskBusiness}},
	} {
		if _, err := c.db.Exec(stmt.query, stmt.args...); err != nil {
			c.t.Fatalf("seed %q: %v", stmt.query, err)
		}
	}
	userID := c.userID
	c.t.Cleanup(func() {
		c.clean(caretTaskBusiness)
		if _, err := c.db.Exec("DELETE FROM users WHERE id = ?", userID); err != nil {
			c.t.Errorf("cleanup user: %v", err)
		}
	})
	c.signIn(userID, email, caretTaskBusiness)
}

// clean removes a business and everything the assistant made in it.
func (c *caretRoutes) clean(businessID int64) {
	c.t.Helper()
	for _, query := range []string{
		"DELETE a FROM flow_task_activity a JOIN flow_tasks t ON t.id = a.task_id WHERE t.business_id = ?",
		"DELETE m FROM flow_project_members m JOIN flow_projects p ON p.id = m.project_id WHERE p.business_id = ?",
		"DELETE s FROM flow_statuses s JOIN flow_projects p ON p.id = s.project_id WHERE p.business_id = ?",
		"DELETE k FROM flow_project_columns k JOIN flow_projects p ON p.id = k.project_id WHERE p.business_id = ?",
		"DELETE FROM flow_tasks WHERE business_id = ?",
		"DELETE FROM flow_projects WHERE business_id = ?",
		"DELETE FROM flow_workspaces WHERE business_id = ?",
		"DELETE FROM subscriptions WHERE business_id = ?",
		"DELETE FROM authorization_business_members WHERE business_id = ?",
		"DELETE FROM user_provisioning_states WHERE business_id = ?",
		"DELETE FROM businesses WHERE id = ?",
	} {
		if _, err := c.db.Exec(query, businessID); err != nil {
			c.t.Errorf("cleanup %q: %v", query, err)
		}
	}
}

func (c *caretRoutes) post(path string, body any) *httptest.ResponseRecorder {
	c.t.Helper()
	raw, err := json.Marshal(body)
	if err != nil {
		c.t.Fatal(err)
	}
	req := httptest.NewRequest(stdhttp.MethodPost, path, strings.NewReader(string(raw)))
	req.AddCookie(&stdhttp.Cookie{Name: "token", Value: c.token})
	req.Header.Set("Authorization", "Bearer "+c.token)
	req.Header.Set("X-Business-Id", strconv.FormatInt(c.businessID, 10))
	req.Header.Set("Content-Type", "application/json")
	rec := httptest.NewRecorder()
	c.handler.ServeHTTP(rec, req)
	return rec
}

type caretEvent struct {
	Type      string         `json:"type"`
	Name      string         `json:"name"`
	BlockID   string         `json:"block_id"`
	SessionID string         `json:"session_id"`
	Mode      string         `json:"mode"`
	Input     map[string]any `json:"input"`
	Preview   string         `json:"preview"`
	Delta     string         `json:"delta"`
	Summary   string         `json:"summary"`
	Output    map[string]any `json:"output"`
	Error     string         `json:"error"`
	Code      string         `json:"code"`
}

// ask sends a message the model answers with reply, and returns the events.
func (c *caretRoutes) ask(reply string) []caretEvent {
	c.t.Helper()
	c.reply = reply
	rec := c.post("/ai/generate-text-stream", map[string]any{"prompt": "Create one task", "user_id": c.userID, "mode": "agent"})
	var events []caretEvent
	body := rec.Body.String()
	scanner := bufio.NewScanner(strings.NewReader(body))
	for scanner.Scan() {
		data, ok := strings.CutPrefix(scanner.Text(), "data: ")
		var event caretEvent
		if ok && json.Unmarshal([]byte(data), &event) == nil {
			events = append(events, event)
			if event.SessionID != "" {
				c.sessionID = event.SessionID
			}
		}
	}
	if len(events) == 0 {
		c.t.Fatalf("no events, status %d: %s", rec.Code, body)
	}
	return events
}

type caretDecision struct {
	Status   string         `json:"status"`
	Message  string         `json:"message"`
	Executed bool           `json:"executed"`
	Output   map[string]any `json:"output"`
}

func caretMarker(name string, input map[string]any) string {
	marker, _ := json.Marshal(map[string]any{"name": name, "input": input})
	return "<tool>" + string(marker) + "</tool>"
}

// propose has the model propose flow.create_task. It returns the proposal a
// person gets to allow, if there is one, and the text of the reply.
func (c *caretRoutes) propose(input map[string]any) (proposal *caretEvent, text string) {
	c.t.Helper()
	return c.proposeTool("flow.create_task", input)
}

func (c *caretRoutes) proposeTool(name string, input map[string]any) (proposal *caretEvent, text string) {
	c.t.Helper()
	for _, event := range c.ask(caretMarker(name, input)) {
		if event.Type == "tool_call" {
			proposal = &event
		}
		if event.Type == "text_delta" {
			text += event.Delta
		}
	}
	return proposal, text
}

func (c *caretRoutes) decide(proposal *caretEvent, decision string) caretDecision {
	c.t.Helper()
	rec := c.post("/caret/tools/decision", map[string]any{
		"tool_call_id": proposal.BlockID, "name": "flow.create_task", "input": proposal.Input, "decision": decision, "mode": proposal.Mode, "session_id": c.sessionID,
	})
	var out caretDecision
	if err := json.Unmarshal(rec.Body.Bytes(), &out); err != nil || rec.Code != stdhttp.StatusOK {
		c.t.Fatalf("decision = %d %s", rec.Code, rec.Body)
	}
	return out
}

// createTask has the model propose flow.create_task and approves it.
func (c *caretRoutes) createTask(input map[string]any) caretDecision {
	c.t.Helper()
	proposal, text := c.propose(input)
	if proposal == nil {
		c.t.Fatalf("the model's proposal was not offered: %s", text)
	}
	return c.decide(proposal, "approve")
}

func (c *caretRoutes) createProject(name string) int64 {
	c.t.Helper()
	rec := c.post("/flow/project/v2/projects", map[string]any{"name": name, "description": "Made by a test", "icon": "folder", "color": "#64C5B9"})
	var out struct {
		Project struct {
			ID string `json:"id"`
		} `json:"project"`
	}
	if err := json.Unmarshal(rec.Body.Bytes(), &out); err != nil || out.Project.ID == "" {
		c.t.Fatalf("create project = %d %s", rec.Code, rec.Body)
	}
	id, _ := strconv.ParseInt(out.Project.ID, 10, 64)
	return id
}

// An owner asks for a task and allows it, through the routes the panel calls.
func TestCaretCreatesATaskInTheNamedProject(t *testing.T) {
	c := newCaretRoutes(t)
	id := c.createProject("Access check")
	for name, projectID := range map[string]any{"number": id, "string": strconv.FormatInt(id, 10)} {
		got := c.createTask(map[string]any{"title": "From the assistant", "project_id": projectID})
		task, _ := got.Output["task"].(map[string]any)
		if !got.Executed || task["project_id"] != float64(id) {
			t.Errorf("project_id as a %s: %+v, want a task in %d", name, got, id)
		}
	}
	got := c.createTask(map[string]any{"title": "From the assistant", "description": "No project"})
	if task, _ := got.Output["task"].(map[string]any); !got.Executed || task["project_id"] == float64(id) {
		t.Errorf("no project: %+v, want a task in My tasks", got)
	}
}

// A task that cannot be read is not offered. The reply says why instead, in
// words that carry nothing internal.
func TestCaretSaysWhyATaskIsNotOffered(t *testing.T) {
	cases := []struct {
		input map[string]any
		want  string
	}{
		{map[string]any{"description": "No title"}, "needs a title"},
		{map[string]any{"input": "Buy milk"}, "needs a title"},
		{map[string]any{"title": "T", "project_id": "Access check"}, "project by its number"},
		{map[string]any{"title": "T", "project": "Access check"}, "project by its number"},
		{map[string]any{"title": "T", "due_date": "tomorrow"}, "due date"},
		{map[string]any{"title": "T", "priority": "normal"}, "priority"},
		{map[string]any{"title": "T", "project_id": 999999999}, "can't add tasks to that project"},
		{map[string]any{"title": "T", "assignee": "Sara"}, "assignee"},
	}
	// One person may ask five times a minute.
	for len(cases) > 0 {
		n := min(4, len(cases))
		batch := cases[:n]
		cases = cases[n:]
		t.Run(batch[0].want, func(t *testing.T) {
			c := newCaretRoutes(t)
			for _, tc := range batch {
				proposal, text := c.propose(tc.input)
				if proposal != nil {
					t.Errorf("%v: offered %q", tc.input, proposal.Preview)
				}
				if !strings.Contains(text, tc.want) || !strings.Contains(text, "No changes were made.") {
					t.Errorf("%v: reply = %q, want it to mention %q", tc.input, text, tc.want)
				}
				if strings.Contains(text, "strconv") {
					t.Errorf("%v: internal text reached the reply: %s", tc.input, text)
				}
			}
			if n := caretCount(t, c.db, "SELECT COUNT(*) FROM flow_tasks WHERE business_id = ?", caretTaskBusiness); n != 0 {
				t.Errorf("refused calls created %d tasks", n)
			}
		})
	}
}

// Models often put a line break beside the proposal. That is not an answer to
// save, and the proposal still has to arrive without an error.
func TestCaretReplyWithOnlyAProposal(t *testing.T) {
	c := newCaretRoutes(t)
	const proposal = `<tool>{"name":"flow.create_task","input":{"title":"T"}}</tool>`
	for _, reply := range []string{proposal, "\n" + proposal + "\n"} {
		var offered, done bool
		for _, event := range c.ask(reply) {
			if event.Error != "" {
				t.Errorf("%q: error %q", reply, event.Error)
			}
			offered = offered || event.Type == "tool_call"
			done = done || event.Type == "done"
		}
		if !offered || !done {
			t.Errorf("%q: offered = %v, done = %v", reply, offered, done)
		}
	}
}

func caretCount(t *testing.T, db *sql.DB, query string, args ...any) int {
	t.Helper()
	var n int
	if err := db.QueryRowContext(context.Background(), query, args...).Scan(&n); err != nil {
		t.Fatal(err)
	}
	return n
}
