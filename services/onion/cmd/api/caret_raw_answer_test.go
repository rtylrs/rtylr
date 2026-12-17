package main

import (
	"encoding/json"
	"fmt"
	"strings"
	"testing"
)

// The whole answers two live chats showed, word for word. The name of the tool
// had been replaced on its way to the screen.
const (
	rawAnswer = `<｜｜DSML｜｜ calls>
<｜｜DSML｜｜ invoke name="business data">
<｜｜DSML｜｜ parameter name="assignee_id" string="true">me</｜｜DSML｜｜ parameter>
<｜｜DSML｜｜ parameter name="active_only" string="false">true</｜｜DSML｜｜ parameter>
<｜｜DSML｜｜ parameter name="limit" string="false">1</｜｜DSML｜｜ parameter>
<｜｜DSML｜｜ parameter name="page" string="false">1</｜｜DSML｜｜ parameter>
</｜｜DSML｜｜ invoke>
</｜｜DSML｜｜ calls>`
	rawSecondRound = `< | | DSML | | calls>
< | | DSML | | invoke name="business data">
< | | DSML | | parameter name="input" string="false">{"query": "[coworker test] bin check"}</ | | DSML | | parameter>
</ | | DSML | | invoke>
</ | | DSML | | calls>`
)

// answer plays the turns of one reply and returns what the person saw: the
// text, the lookups that ran and the error, if the reply ended in one.
func (c *caretRoutes) answer(turns ...string) (text string, lookups []caretEvent, failure *caretEvent) {
	c.t.Helper()
	c.turns, c.script = nil, turns
	for _, event := range c.ask("") {
		switch event.Type {
		case "text_delta":
			text += event.Delta
		case "tool_result":
			lookups = append(lookups, event)
		case "error":
			failure = &event
		}
	}
	return text, lookups, failure
}

// savedReply is the last answer of the chat as a reload gets it.
func (c *caretRoutes) savedReply() (content string, blocks []caretSavedBlock) {
	c.t.Helper()
	var out struct {
		Messages []struct {
			Role    string `json:"role"`
			Content string `json:"content"`
			Blocks  string `json:"blocks_json"`
		} `json:"messages"`
	}
	c.read("/hub/memory/v1/chats/"+c.sessionID+"/messages", &out)
	if len(out.Messages) == 0 || out.Messages[len(out.Messages)-1].Role != "assistant" {
		return "", nil
	}
	last := out.Messages[len(out.Messages)-1]
	if err := json.Unmarshal([]byte(last.Blocks), &blocks); err != nil {
		c.t.Fatalf("blocks %q: %v", last.Blocks, err)
	}
	return last.Content, blocks
}

type caretSavedBlock struct {
	Type    string `json:"type"`
	Name    string `json:"name"`
	Code    string `json:"code"`
	Content string `json:"content"`
}

// A call in the model's own markup runs like any other, in the first turn of a
// reply and in a later one, and the person reads the answer, not the markup.
func TestCaretRunsACallInTheModelsOwnMarkup(t *testing.T) {
	for _, pieces := range []int{0, 1, 7} {
		t.Run(fmt.Sprintf("pieces of %d", pieces), func(t *testing.T) {
			c := newCaretRoutes(t)
			c.pieces = pieces
			id := c.createProject("Shop fitting")
			c.addTasks(id, c.userID, "Open 1", "Open 2")
			first := strings.ReplaceAll(rawAnswer, "business data", "flow.list_tasks")
			second := strings.ReplaceAll(strings.ReplaceAll(rawSecondRound, "business data", "flow.list_tasks"), `"query": "[coworker test] bin check"`, `"assignee_id": "me", "limit": 2`)

			text, lookups, failure := c.answer(first, "Two, I think. "+second, "You have 2 open tasks.")
			if failure != nil || len(lookups) != 2 || lookups[0].Output["total"] != 2.0 || lookups[1].Output["page_size"] != 2.0 {
				t.Fatalf("lookups = %+v, failure = %+v", lookups, failure)
			}
			saved, _ := c.savedReply()
			for name, got := range map[string]string{"screen": text, "chat": saved} {
				if strings.Contains(got, "DSML") || !strings.Contains(got, "You have 2 open tasks.") {
					t.Errorf("%s: %q", name, got)
				}
			}
		})
	}
}

// A call of a tool that does not exist gives the model one more turn with the
// names of the tools there are. When that does not help either, the person
// reads a plain sentence.
func TestCaretAnswersACallOfAToolThatDoesNotExist(t *testing.T) {
	for name, raw := range map[string]string{"first answer": rawAnswer, "later answer": rawSecondRound, "marker": caretMarker("business data", map[string]any{"limit": 1})} {
		t.Run(name, func(t *testing.T) {
			c := newCaretRoutes(t)
			c.pieces = 5
			id := c.createProject("[coworker test] bin check")
			c.addTasks(id, c.userID, "Open 1")
			lookup := caretMarker("flow.list_tasks", map[string]any{"assignee_id": "me"})
			preface := "I'll find the project first so the task lands in the right place."

			text, lookups, failure := c.answer(preface+lookup, raw, caretMarker("flow.list_tasks", map[string]any{"limit": 3}), "It is in the list.")
			if failure != nil || len(lookups) != 2 || !strings.HasSuffix(text, "It is in the list.") || strings.Contains(text, "DSML") {
				t.Errorf("put right: text = %q, lookups = %d, failure = %+v", text, len(lookups), failure)
			}
			if len(c.turns) != 4 || !strings.Contains(c.turns[2], "hr.list_locations") || !strings.Contains(c.turns[2], "does not exist") {
				t.Errorf("the model was not told which tools there are, %d turns", len(c.turns))
			}

			for _, opening := range []string{"", preface + lookup} {
				turns := []string{raw, raw, raw, raw, raw}
				if opening != "" {
					turns = append([]string{opening}, turns...)
				}
				text, _, failure = c.answer(turns...)
				if failure == nil || failure.Code != "reply_failed" || strings.Contains(text+failure.Error, "DSML") {
					t.Errorf("kept repeating it after %q: text = %q, failure = %+v", opening, text, failure)
				}
				// The call, one more turn, and the last word without tools.
				if want := len(turns) - 2; len(c.turns) != want {
					t.Errorf("%d turns, want %d", len(c.turns), want)
				}
				if saved, _ := c.savedReply(); strings.Contains(saved, "DSML") || !strings.Contains(saved, "couldn't finish") {
					t.Errorf("saved = %q", saved)
				}
			}
		})
	}
}

// A model that fails is asked once more. When it fails again the person reads
// what happened and what to do, and still does after a reload.
func TestCaretSaysPlainlyThatAnAnswerFailed(t *testing.T) {
	c := newCaretRoutes(t)
	text, _, failure := c.answer(caretModelFails, "You have 2 open tasks.")
	if failure != nil || text != "You have 2 open tasks." || len(c.turns) != 2 {
		t.Errorf("second try: text = %q, failure = %+v, turns = %d", text, failure, len(c.turns))
	}

	lookup := caretMarker("flow.list_tasks", map[string]any{"assignee_id": "me"})
	for name, turns := range map[string][]string{
		"nothing on screen": {caretModelFails, caretModelFails},
		"after a lookup":    {"Let me check." + lookup, caretModelFails, caretModelFails},
		"mid-sentence":      {"You have " + caretModelFails, caretModelFails},
	} {
		text, _, failure := c.answer(turns...)
		if failure == nil || failure.Code != "reply_failed" || failure.Error != "I couldn't finish this answer. Nothing was changed. Please try again." {
			t.Errorf("%s: failure = %+v", name, failure)
			continue
		}
		if len(c.turns) != len(turns) {
			t.Errorf("%s: %d turns, want %d", name, len(c.turns), len(turns))
		}
		saved, blocks := c.savedReply()
		last := caretSavedBlock{}
		if len(blocks) > 0 {
			last = blocks[len(blocks)-1]
		}
		if !strings.HasSuffix(saved, failure.Error) || !strings.HasPrefix(saved, strings.TrimSpace(text)) || last.Type != "notice" || last.Code != "reply_failed" || last.Content != failure.Error {
			t.Errorf("%s: saved %q, last block %+v", name, saved, last)
		}
		if strings.Contains(saved, "overloaded") {
			t.Errorf("%s: internal text in the chat: %q", name, saved)
		}
	}
}

// Once a step changed something there is no second try, neither by the server
// nor offered to the person: it could change the same thing twice.
func TestCaretNeverTriesAChangeTwice(t *testing.T) {
	change := caretMarker("portal.customize", map[string]any{"area": "rail", "id": "caret", "group": "top", "position": "first"})
	for name, turns := range map[string][]string{
		"the stream breaks after the call": {change + caretModelFails, change, "Done."},
		"the next turn breaks":             {"Moving it." + change, caretModelFails, change, "Done."},
	} {
		c := newCaretRoutes(t)
		_, lookups, failure := c.answer(turns...)
		if failure == nil || failure.Code != "reply_failed_after_change" || strings.Contains(failure.Error, "Nothing was changed") {
			t.Errorf("%s: failure = %+v", name, failure)
		}
		if len(lookups) != 1 || lookups[0].Name != "" && lookups[0].Name != "portal.customize" || len(c.turns) != len(turns)-2 {
			t.Errorf("%s: %d steps in %d turns: %+v", name, len(lookups), len(c.turns), lookups)
		}
		if _, blocks := c.savedReply(); len(blocks) < 2 || blocks[len(blocks)-2].Name != "portal.customize" {
			t.Errorf("%s: the step is not in the chat: %+v", name, blocks)
		}
	}

	// A proposal is the answer: it stays, and is not made a second time.
	c := newCaretRoutes(t)
	proposals := 0
	for _, event := range func() []caretEvent {
		c.script = []string{caretMarker("flow.create_task", map[string]any{"title": "Call"}) + caretModelFails}
		return c.ask(caretMarker("flow.create_task", map[string]any{"title": "Call again"}))
	}() {
		if event.Type == "error" {
			t.Errorf("a proposal ended in %q", event.Error)
		}
		if event.Type == "tool_call" {
			proposals++
			c.decide(&event, "approve")
		}
	}
	if n := caretCount(t, c.db, "SELECT COUNT(*) FROM flow_tasks WHERE business_id = ?", caretTaskBusiness); proposals != 1 || n != 1 {
		t.Errorf("%d proposals made %d tasks, want one of each", proposals, n)
	}
}
