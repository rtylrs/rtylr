package handlers

import (
	"context"
	"net/http"
	"strings"

	"github.com/voxire/onion/internal/modules/caret/internal/application"
	"github.com/voxire/onion/internal/platform/logger"
	"github.com/voxire/onion/internal/platform/snips"
)

// Why a reply has no answer. The client says it in the person's language and
// offers to ask again after the first one only: once a step changed something,
// asking again could change it twice.
const (
	replyFailed            = "reply_failed"
	replyFailedAfterChange = "reply_failed_after_change"
)

var replyFailureTexts = map[string]string{
	replyFailed:            "I couldn't finish this answer. Nothing was changed. Please try again.",
	replyFailedAfterChange: "I couldn't finish this answer. A change may already be made, so check it before you ask again.",
}

// failReply ends a reply the model did not finish with a plain sentence, on
// the screen and in the chat.
func (h *GenerateTextStreamHandler) failReply(ctx context.Context, w http.ResponseWriter, req *GenerateTextStreamRequest, renderer *streamEventRenderer, cause string) {
	code := replyFailed
	if renderer.changeStarted {
		code = replyFailedAfterChange
	}
	logger.Ctx(ctx).Warn("Caret reply failed", logger.String("code", code), logger.String("cause", cause))
	text := replyFailureTexts[code]
	if err := WriteEvent(w, flushResponse(w), StreamEvent{Type: EventError, MessageID: renderer.messageID, Code: code, Error: text}); err != nil {
		logger.Ctx(ctx).Error("Failed to write the reply failure", logger.Error(err))
	}
	content := strings.TrimSpace(renderer.fullResponse.String() + "\n\n" + text)
	if _, err := h.saveReply(context.WithoutCancel(ctx), w, req.SessionID, int(req.UserID), content); err != nil {
		logger.Ctx(ctx).Error("Failed to save the reply failure", logger.Error(err))
	}
}

// unreachedProvider marks a stream that never started, which costs nothing.
const unreachedProvider = "unreached"

// failedStream is the stream of a provider that could not be reached at all.
func failedStream(err error) <-chan snips.StreamToken {
	tokens := make(chan snips.StreamToken, 1)
	tokens <- snips.StreamToken{Provider: unreachedProvider, Error: err.Error(), Done: true}
	close(tokens)
	return tokens
}

// unknownToolReason tells the model which tools it can call instead.
func unknownToolReason(mode CaretMode) string {
	tools := application.PromptToolsForMode(mode)
	names := make([]string, len(tools))
	for i, tool := range tools {
		names[i] = tool.Name
	}
	return "This tool does not exist. Call one of these by its exact name, or answer without a tool: " + strings.Join(names, ", ")
}
