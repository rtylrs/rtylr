package handlers

import (
	"context"
	"errors"
	"net/http"
	"strings"
	"testing"

	"github.com/voxire/onion/internal/platform/onekiterrors"
)

// describingExecutor describes a task from its title and refuses one without.
type describingExecutor struct{ err error }

func (describingExecutor) ExecuteCaretTool(context.Context, string, map[string]any) (map[string]any, bool, error) {
	return nil, false, nil
}

func (e describingExecutor) DescribeCaretTool(_ context.Context, name string, input map[string]any) (string, bool, error) {
	if name != "flow.create_task" {
		return "", false, nil
	}
	title, _ := input["title"].(string)
	if title == "" {
		return "", true, e.err
	}
	return "create the task " + title, true, nil
}

const untitledTask = `<tool>{"name":"flow.create_task","input":{"description":"x"}}</tool>`

func TestARefusedProposalIsExplained(t *testing.T) {
	public := describingExecutor{err: onekiterrors.New(http.StatusBadRequest, "The task needs a title")}
	const reason = "The task needs a title. No changes were made."

	t.Run("the model puts it right", func(t *testing.T) {
		ai := &sequencedAI{replies: []string{`<tool>{"name":"flow.create_task","input":{"title":"Call"}}</tool>`}}
		body := runLoop(t, ai, untitledTask, public, 2)
		if !strings.Contains(body, "I am about to create the task Call. Confirm before I make any changes.") || strings.Contains(body, reason) {
			t.Errorf("body = %s", body)
		}
		if len(ai.prompts) != 1 || !strings.Contains(ai.prompts[0], "The task needs a title") {
			t.Errorf("the model was not told why: %q", ai.prompts)
		}
	})
	t.Run("the model keeps repeating it after some text", func(t *testing.T) {
		ai := &sequencedAI{replies: []string{untitledTask, untitledTask, untitledTask, untitledTask}}
		body := runLoop(t, ai, "I'll set that up."+untitledTask, public, 2)
		if strings.Contains(body, `"requires_approval":true`) || strings.Count(body, reason) != 1 {
			t.Errorf("body = %s", body)
		}
	})
	t.Run("beside one that can run", func(t *testing.T) {
		body := runLoop(t, &sequencedAI{}, untitledTask+`<tool>{"name":"flow.create_task","input":{"title":"Call"}}</tool>`, public, 2)
		if !strings.Contains(body, "create the task Call") || strings.Count(body, reason) != 1 {
			t.Errorf("body = %s", body)
		}
	})
	t.Run("internal errors stay internal", func(t *testing.T) {
		body := runLoop(t, &sequencedAI{replies: []string{untitledTask, untitledTask, untitledTask, untitledTask}}, untitledTask, describingExecutor{err: errors.New("dial tcp 10.0.0.1")}, 2)
		if strings.Contains(body, "10.0.0.1") || strings.Contains(body, `"requires_approval":true`) {
			t.Errorf("body = %s", body)
		}
	})
}

// A long value is cut where the person can see it.
func TestPreviewCutsLongValuesWithDots(t *testing.T) {
	got := previewValue(strings.Repeat("ب", 200))
	if !strings.HasSuffix(got, `..."`) || len([]rune(got)) > 90 {
		t.Errorf("preview = %s", got)
	}
}
