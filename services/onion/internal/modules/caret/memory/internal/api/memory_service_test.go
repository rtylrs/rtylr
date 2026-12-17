package api

import (
	"context"
	"encoding/json"
	"errors"
	"net/http"
	"strings"
	"testing"

	"github.com/voxire/onion/internal/modules/caret/memory/internal/application"
	"github.com/voxire/onion/internal/modules/caret/memory/internal/domain"
	"github.com/voxire/onion/internal/modules/caret/memory/internal/infrastructure"
	authPkg "github.com/voxire/onion/internal/platform/auth"
	hubmemoryv1 "github.com/voxire/voxie/gen/go/hub/memory/v1"
)

type chatSessionLookupErrorRepository struct {
	*infrastructure.Repository
	err error
}

func (r chatSessionLookupErrorRepository) GetChatSession(context.Context, string, int) (*domain.ChatSession, error) {
	return nil, r.err
}

func TestGetChatMessagesReturnsNotFoundForUnownedSession(t *testing.T) {
	repository := chatSessionLookupErrorRepository{
		Repository: infrastructure.NewRepository(nil),
		err:        application.ErrChatSessionNotFound,
	}
	service := application.NewService(repository)
	api := NewMemoryAPI(service)
	ctx := authPkg.WithAuthUser(context.Background(), &authPkg.AuthUser{UserID: 7, BusinessID: 1})

	_, err := api.GetChatMessages(ctx, &hubmemoryv1.GetChatMessagesRequest{SessionId: "missing"})
	if err == nil {
		t.Fatal("expected a not-found error")
	}

	var httpError interface{ HTTPStatusCode() int }
	if !errors.As(err, &httpError) {
		t.Fatalf("error %T does not expose an HTTP status", err)
	}
	if got := httpError.HTTPStatusCode(); got != http.StatusNotFound {
		t.Fatalf("HTTP status = %d, want %d", got, http.StatusNotFound)
	}
}

// Chats saved before every form of call markup was recognised still hold some.
func TestOldCallMarkupIsNotShownAgain(t *testing.T) {
	const markup = "<｜｜DSML｜｜ calls>\n<｜｜DSML｜｜ invoke name=\"business data\">\n</｜｜DSML｜｜ invoke>\n</｜｜DSML｜｜ calls>"
	blocks, err := json.Marshal(map[string]any{"blocks": []any{
		map[string]any{"type": "text", "content": "Let me look.\n" + markup},
		map[string]any{"type": "tool_call", "name": "flow.list_tasks", "output": json.RawMessage(`{"id":9007199254740993}`)},
	}})
	if err != nil {
		t.Fatal(err)
	}
	got := messageToProto(domain.ConversationMessage{Role: "assistant", Content: "Let me look.\n" + markup, Metadata: string(blocks)})
	if got.GetContent() != "Let me look." || strings.Contains(got.GetBlocksJson(), "DSML") || !strings.Contains(got.GetBlocksJson(), "9007199254740993") || !strings.Contains(got.GetBlocksJson(), "Let me look.") {
		t.Errorf("content = %q, blocks = %s", got.GetContent(), got.GetBlocksJson())
	}
	// What the person wrote stays as they wrote it.
	if got := messageToProto(domain.ConversationMessage{Role: "user", Content: markup}); got.GetContent() != markup {
		t.Errorf("the person's message = %q", got.GetContent())
	}
}
