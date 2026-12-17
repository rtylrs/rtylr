import React from "react";
import { RefreshCcw } from "lucide-react";
import { useCaretHost } from "../../host";
import { caretRadius, caretTokens } from "../../ui/tokens";
import type { NoticeBlock } from "../../types/message";

/** The only failure after which asking again can change nothing twice. */
const REPLY_FAILED = "reply_failed";

interface ReplyNoticeProps {
  notice: NoticeBlock;
  onTryAgain?: () => void;
}

/** One plain sentence for a reply that failed, with a way to ask again. */
const ReplyNotice: React.FC<ReplyNoticeProps> = ({ notice, onTryAgain }) => {
  const { replyFailures } = useCaretHost();
  return (
    <div
      style={{
        display: "flex",
        flexDirection: "column",
        alignItems: "flex-start",
        gap: 10,
        margin: "8px 0",
      }}
    >
      <span>{replyFailures?.texts[notice.code] ?? notice.content}</span>
      {onTryAgain && notice.code === REPLY_FAILED && (
        <button
          type="button"
          onClick={onTryAgain}
          style={{
            display: "inline-flex",
            alignItems: "center",
            gap: 8,
            minHeight: 44,
            padding: "0 14px",
            border: `1px solid ${caretTokens.borderStrong}`,
            borderRadius: caretRadius.lg,
            background: caretTokens.surfaceHigh,
            color: caretTokens.text,
            font: "inherit",
            cursor: "pointer",
          }}
        >
          <RefreshCcw size={14} aria-hidden="true" />
          {replyFailures?.tryAgain ?? "Try again"}
        </button>
      )}
    </div>
  );
};

export default ReplyNotice;
