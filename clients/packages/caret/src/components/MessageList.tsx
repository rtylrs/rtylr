import React from "react";
import MessageBubble from "./MessageBubble";
import { useScrollToBottom } from "../hooks/useScrollToBottom";
import type { CaretMessage } from "../types/message";
import type { ReplyRating } from "./MessageActions";

export interface MessageListProps {
  messages: CaretMessage[];
  isStreaming: boolean;
  scrollKey?: string;
  showThinking?: boolean;
  onApproveTool?: (id: string) => void;
  onDenyTool?: (id: string) => void;
  onRateMessage?: (messageId: string, rating: ReplyRating, reason?: string) => void;
  /** Sends a question again after its reply failed. */
  onAskAgain?: (prompt: string) => void;
}

/** The question to send again. One with a file has to be sent by hand, since
 *  the file is no longer here. */
function repeatablePrompt(message?: CaretMessage): string | undefined {
  if (message?.role !== "user" || message.attachments?.length) return undefined;
  if (message.content?.includes("\n\n[Attached file ")) return undefined;
  return message.content?.trim() || undefined;
}

export const MessageList: React.FC<MessageListProps> = ({
  messages,
  isStreaming,
  scrollKey,
  showThinking,
  onApproveTool,
  onDenyTool,
  onRateMessage,
  onAskAgain,
}) => {
  const scrollRef = useScrollToBottom<HTMLDivElement>(
    [messages.length, isStreaming],
    scrollKey,
  );

  return (
    <div
      className="caret-message-list"
      ref={scrollRef}
      style={{
        flex: 1,
        overflowY: "auto",
        padding: "16px",
      }}
      aria-live="polite"
      aria-atomic="false"
    >
      {messages.map((msg, i) => {
        const isLastAssistant =
          i === messages.length - 1 && msg.role === "assistant";
        const question = isLastAssistant
          ? repeatablePrompt(messages[i - 1])
          : undefined;
        return (
          <MessageBubble
            key={msg.id}
            message={msg}
            isStreaming={isLastAssistant && isStreaming}
            showThinking={showThinking}
            onApproveTool={onApproveTool}
            onDenyTool={onDenyTool}
            onRate={onRateMessage}
            onTryAgain={
              onAskAgain && question ? () => onAskAgain(question) : undefined
            }
          />
        );
      })}
    </div>
  );
};

export default MessageList;
