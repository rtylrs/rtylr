package handlers

import (
	"context"
	"net/http/httptest"
	"strings"
	"testing"

	"github.com/voxire/onion/internal/modules/caret/internal/application"
	"github.com/voxire/onion/internal/platform/snips"
)

func runLoop(t *testing.T, ai *sequencedAI, first string, executor ToolExecutor, continuations int) string {
	t.Helper()
	handler := &GenerateTextStreamHandler{AiService: ai, MemoryService: &detachedMemoryFake{}, ToolExecutors: []ToolExecutor{executor}}
	rec := httptest.NewRecorder()
	tokens := make(chan snips.StreamToken, 2)
	tokens <- snips.StreamToken{Text: first}
	tokens <- snips.StreamToken{Done: true}
	close(tokens)
	handler.streamTokensToClient(
		context.Background(), rec, tokens, make(chan bool),
		&GenerateTextStreamRequest{SessionID: "session-1", UserID: 7, EnhancedPrompt: "who is on my team and what is Rana's role?"},
		1, 7, cacheWritePlan{Mode: string(application.ModeAgent), ToolBudget: 10, ContinuationBudget: continuations}, nil,
	)
	return rec.Body.String()
}

// A task that keeps needing tools still ends in an answer: once the round
// budget is spent, a final round with tools off explains what ran.
func TestAgentLoopAlwaysEndsWithAnAnswer(t *testing.T) {
	ai := &sequencedAI{replies: []string{
		`<tool>{"name":"hr.list_employees","input":{}}</tool>`,
		`<tool>{"name":"hr.list_departments","input":{}}</tool>`,
		`Rana is on Operations. <tool>{"name":"hr.list_locations","input":{}}</tool>`,
	}}
	executor := namedToolExecutor{
		"tools.search":        {"tools": []string{"hr.list_employees"}},
		"hr.list_employees":   {"employees": []string{"Rana"}},
		"hr.list_departments": {"departments": []string{"Operations"}},
		"hr.list_locations":   {"locations": []string{"Beirut"}},
	}
	body := runLoop(t, ai, `<tool>{"name":"tools.search","input":{"query":"team"}}</tool>`, executor, 2)

	if len(ai.prompts) != 3 {
		t.Fatalf("expected 2 tool rounds plus a final answer round, got %d provider calls", len(ai.prompts))
	}
	final := ai.prompts[2]
	if !strings.Contains(final, "No more tools can run") {
		t.Fatalf("final round must ask for an answer with tools off:\n%.400s", final[len(final)-400:])
	}
	if strings.Contains(body, "hr.list_locations") {
		t.Fatal("a tool requested in the final round must not run")
	}
	if !strings.Contains(body, "Rana is on Operations.") {
		t.Fatalf("final answer missing: %s", body)
	}
}

// Each follow-up round sees what was already said, so it continues the
// reply instead of starting over.
func TestAgentLoopContinuesTheReplySoFar(t *testing.T) {
	ai := &sequencedAI{replies: []string{"Your team is Rana."}}
	executor := namedToolExecutor{"hr.list_employees": {"employees": []string{"Rana"}}}
	runLoop(t, ai, `Let me check your team. <tool>{"name":"hr.list_employees","input":{}}</tool>`, executor, 5)

	if len(ai.prompts) != 1 {
		t.Fatalf("expected one follow-up round, got %d", len(ai.prompts))
	}
	if !strings.Contains(ai.prompts[0], "<reply_so_far>Let me check your team.</reply_so_far>") {
		t.Fatalf("follow-up round did not see the reply so far")
	}
}

type searchSequence struct{ calls int }

func (s *searchSequence) ExecuteCaretTool(_ context.Context, name string, _ map[string]any) (map[string]any, bool, error) {
	if name != "web.search" {
		return nil, false, nil
	}
	s.calls++
	if s.calls > 1 {
		return nil, true, errSearchUnavailable
	}
	return map[string]any{"sources": []map[string]string{{"title": "Report", "url": "https://example.com/r"}}}, true, nil
}

var errSearchUnavailable = errorString("web search returned no usable results")

type errorString string

func (e errorString) Error() string { return string(e) }

// A failed follow-up search must not throw away a search that worked.
func TestFailedFollowUpSearchStillAnswersFromTheFirst(t *testing.T) {
	ai := &sequencedAI{replies: []string{
		`<tool>{"name":"web.search","input":{"query":"refined query"}}</tool>`,
		"Here is what the first report says.",
	}}
	body := runLoop(t, ai, `<tool>{"name":"web.search","input":{"query":"first query"}}</tool>`, &searchSequence{}, 5)

	if strings.Contains(body, "couldn't complete the web search") {
		t.Fatalf("canned failure replaced a usable answer: %s", body)
	}
	if !strings.Contains(body, "Here is what the first report says.") {
		t.Fatalf("answer missing: %s", body)
	}
}

// droppingAI fails its first stream after some text; later calls succeed.
type droppingAI struct{ prompts []string }

func (d *droppingAI) IsAvailable() bool          { return true }
func (d *droppingAI) GetPrimaryProvider() string { return "test" }
func (d *droppingAI) GenerateTextStream(_ context.Context, prompt string) (<-chan snips.StreamToken, error) {
	d.prompts = append(d.prompts, prompt)
	tokens := make(chan snips.StreamToken, 3)
	tokens <- snips.StreamToken{Text: "and the rest of the answer."}
	tokens <- snips.StreamToken{Done: true}
	close(tokens)
	return tokens, nil
}

// A provider that fails partway through is retried once from the text that
// was already shown, instead of ending the reply with an error.
func TestReplyRecoversFromAProviderFailingMidway(t *testing.T) {
	ai := &droppingAI{}
	memory := &detachedMemoryFake{}
	handler := &GenerateTextStreamHandler{AiService: ai, MemoryService: memory}
	tokens := make(chan snips.StreamToken, 3)
	tokens <- snips.StreamToken{Text: "Here is the first part " + strings.Repeat("of the reply ", 20)}
	tokens <- snips.StreamToken{Error: "provider connection reset"}
	close(tokens)
	rec := httptest.NewRecorder()

	handler.streamTokensToClient(context.Background(), rec, tokens, make(chan bool),
		&GenerateTextStreamRequest{SessionID: "s", UserID: 7, EnhancedPrompt: "explain"}, 1, 7,
		cacheWritePlan{Mode: string(application.ModeAgent), ContinuationBudget: 5}, nil)

	body := rec.Body.String()
	if strings.Contains(body, "provider connection reset") {
		t.Fatalf("the error must not reach the person when the retry works: %s", body)
	}
	if len(ai.prompts) != 1 || !strings.Contains(ai.prompts[0], "<reply_so_far>Here is the first part") || !strings.Contains(ai.prompts[0], "cut off by a connection error") {
		t.Fatalf("retry must continue from the reply so far: %v", ai.prompts)
	}
	if memory.storeCalls != 1 || !strings.Contains(memory.storedContent, "and the rest of the answer.") {
		t.Fatalf("recovered reply not saved: %q", memory.storedContent)
	}
}

// With nothing on screen yet there is nothing to continue: the same question is
// asked again.
func TestReplyFailureWithoutTextIsAskedOnceMore(t *testing.T) {
	ai := &droppingAI{}
	handler := &GenerateTextStreamHandler{AiService: ai, MemoryService: &detachedMemoryFake{}}
	tokens := make(chan snips.StreamToken, 1)
	tokens <- snips.StreamToken{Error: "provider unavailable"}
	close(tokens)
	rec := httptest.NewRecorder()
	handler.streamTokensToClient(context.Background(), rec, tokens, make(chan bool),
		&GenerateTextStreamRequest{SessionID: "s", UserID: 7, EnhancedPrompt: "explain"}, 1, 7,
		cacheWritePlan{Mode: string(application.ModeAgent)}, nil)
	if body := rec.Body.String(); strings.Contains(body, "provider unavailable") || !strings.Contains(body, "and the rest of the answer.") || len(ai.prompts) != 1 || ai.prompts[0] != "explain" {
		t.Fatalf("expected an answer to the same question: %s %v", body, ai.prompts)
	}
}

// Tools that run without any words after them still end in an answer.
func TestAgentLoopAnswersWhenTheModelGoesSilentAfterTools(t *testing.T) {
	ai := &sequencedAI{replies: []string{"", "You have 3 open tasks."}}
	executor := namedToolExecutor{"flow.list_tasks": {"tasks": []string{"a", "b", "c"}}}
	body := runLoop(t, ai, `<tool>{"name":"flow.list_tasks","input":{"assignee":"me"}}</tool>`, executor, 5)
	if !strings.Contains(body, "You have 3 open tasks.") || strings.Contains(body, "empty response") {
		t.Fatalf("expected a recovered answer:\n%s", body)
	}
	if last := ai.prompts[len(ai.prompts)-1]; !strings.Contains(last, "No more tools can run") {
		t.Fatal("the recovery round must have tools off")
	}
}
