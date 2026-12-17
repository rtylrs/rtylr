import type { CaretMode } from "./mode";

export type MessageRole = "user" | "assistant" | "system" | "tool";

export interface ThinkingBlock {
  id: string;
  type: "thinking";
  content: string;
  durationMs?: number;
}

export interface TextBlock {
  id: string;
  type: "text";
  content: string;
}

export interface ToolCallBlock {
  id: string;
  type: "tool_call";
  name: string;
  mode?: CaretMode;
  input: Record<string, unknown>;
  status: "pending" | "approved" | "denied" | "running" | "success" | "error";
  output?: unknown;
  preview?: string;
  summary?: string;
  error?: string;
  requiresApproval?: boolean;
}

/** Says in one sentence why a reply has no answer. */
export interface NoticeBlock {
  id: string;
  type: "notice";
  /** What went wrong, for the host app's own wording. */
  code: string;
  /** English wording, for a code the host app does not know. */
  content: string;
}

export type ContentBlock =
  | TextBlock
  | ThinkingBlock
  | ToolCallBlock
  | NoticeBlock;

export interface CaretImageAttachment {
  name: string;
  /** Empty for a text file, which is shown by name. */
  dataUrl: string;
  kind?: "image" | "file";
}

export interface CaretMessage {
  id: string;
  role: MessageRole;
  blocks: ContentBlock[];
  createdAt: string;
  /** Legacy/flattened content used when blocks aren't populated yet. */
  content?: string;
  attachments?: CaretImageAttachment[];
  /** How long the reply took, from sending the prompt to the last token. */
  responseMs?: number;
  /** The saved message's id, once the server has stored the reply. */
  storedId?: string;
  /** Next questions the reply suggests, shown as buttons under it. */
  followUps?: string[];
}
