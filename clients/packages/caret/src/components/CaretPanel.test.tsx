import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
  act,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import CaretPanel, { type CaretChatOnlyOptions } from "./CaretPanel";
import { CaretHostProvider, type CaretHost } from "../host";
import { useCaretStore } from "../stores/caretStore";
import { useCaretSettingsStore } from "../stores/settingsStore";
import { useCaretUIStore } from "../stores/uiStore";

const memoryClient = vi.hoisted(() => ({
  getChatMessages: vi.fn(),
  listChats: vi.fn(),
  listProjects: vi.fn(),
  deleteChat: vi.fn(),
}));

vi.mock("../lib/memoryClient", () => ({
  createMemoryClient: () => memoryClient,
}));

type HistoryResolver = (value: {
  messages: Array<{ role: string; content: string; createdAt: string }>;
}) => void;

let resolveHistory: HistoryResolver | null = null;

function renderPanel(
  host: CaretHost = {},
  chatOnly?: CaretChatOnlyOptions,
): void {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  render(
    <QueryClientProvider client={queryClient}>
      <CaretHostProvider value={host}>
        <CaretPanel
          appId="dash"
          chatOnly={chatOnly}
          userId={1}
          apiBaseUrl="http://127.0.0.1:9"
        />
      </CaretHostProvider>
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  vi.clearAllMocks();
  resolveHistory = null;
  useCaretUIStore.setState({ view: "chat" });
  useCaretSettingsStore.setState({ voiceEnabled: false, mode: "ask" });
  memoryClient.listChats.mockResolvedValue({ chats: [] });
  memoryClient.listProjects.mockResolvedValue({ projects: [] });
  memoryClient.getChatMessages.mockImplementation(
    () =>
      new Promise((resolve) => {
        resolveHistory = resolve;
      }),
  );

  const state = useCaretStore.getState();
  for (const tab of state.tabs.slice(1)) state.closeTab(tab.id);
  const emptyTabId = useCaretStore.getState().activeTabId;
  useCaretStore.getState().reset(emptyTabId);
  // Open a saved chat: its transcript is fetched when the panel mounts.
  const payload = btoa(JSON.stringify({ user_id: 1, business_id: 101 }))
    .replace(/\+/g, "-")
    .replace(/\//g, "_")
    .replace(/=+$/, "");
  document.cookie = `token=eyJhbGciOiJub25lIn0.${payload}.sig; path=/`;
  useCaretStore
    .getState()
    .newTab({ sessionId: "chat-1", title: "Weekly report" });
  useCaretStore.getState().open();
});

afterEach(() => {
  vi.unstubAllGlobals();
  document.cookie = "token=; Expires=Thu, 01 Jan 1970 00:00:00 GMT; Max-Age=0; path=/";
});

describe("CaretPanel new chats", () => {
  it.each([
    { view: "chat" as const, projectId: null },
    { view: "history" as const, projectId: "project-123" },
  ])(
    "creates a sendable chat from the $view button and preserves its project",
    async ({ view, projectId }) => {
      useCaretStore.getState().newTab({ projectId });
      useCaretUIStore.getState().setView(view);
      const fetchMock = vi
        .fn()
        .mockResolvedValue(
          new Response(
            'data: {"type":"session","sessionId":"new-session"}\n\ndata: {"type":"text_delta","messageId":"reply","delta":"Hello there."}\n\ndata: {"type":"done"}\n\n',
            { headers: { "Content-Type": "text/event-stream" } },
          ),
        );
      vi.stubGlobal("fetch", fetchMock);
      renderPanel();

      fireEvent.click(
        view === "chat"
          ? screen.getByLabelText("New chat")
          : screen.getByRole("button", { name: "New chat" }),
      );
      fireEvent.change(screen.getByLabelText("Message Caret"), {
        target: { value: "Hello" },
      });
      fireEvent.click(screen.getByRole("button", { name: "Send message" }));

      await waitFor(() =>
        expect(screen.getByText("Hello there.")).not.toBeNull(),
      );
      expect(fetchMock).toHaveBeenCalledTimes(1);
      const request = JSON.parse(fetchMock.mock.calls[0][1].body);
      expect(request.project_id).toBe(projectId ?? "");
      const persisted = JSON.parse(
        localStorage.getItem("caret-session:101") ?? "{}",
      );
      expect(
        persisted.state.tabs.find(
          (tab: { sessionId: string | null }) =>
            tab.sessionId === "new-session",
        ).projectId,
      ).toBe(projectId);
    },
  );
});

describe("CaretPanel with only the open chat", () => {
  const chatOnly = {
    title: "كيف يمكنني مساعدتك؟",
    composerPlaceholder: "اسأل هنا",
    starters: ["كيف أعلّق طلبًا؟", "كيف أسترد مبلغ طلب؟"],
  };

  it("shows the given starters and only the chat controls", async () => {
    // Another view was open.
    useCaretUIStore.setState({ view: "history" });
    renderPanel({}, chatOnly);

    expect(screen.getByText(chatOnly.title)).not.toBeNull();
    const rows = document.querySelectorAll(".caret-hero-row");
    expect([...rows].map((row) => row.textContent)).toEqual(chatOnly.starters);
    expect(screen.getByLabelText("Message Caret").getAttribute("placeholder")).toBe(
      chatOnly.composerPlaceholder,
    );
    expect(screen.getByLabelText("New chat")).not.toBeNull();
    for (const label of ["History", "Settings"])
      expect(screen.queryByLabelText(label)).toBeNull();
    expect(screen.queryByLabelText(/^Approval mode/)).toBeNull();

    fireEvent.change(screen.getByLabelText("Message Caret"), {
      target: { value: "/" },
    });
    expect(screen.queryByRole("listbox")).toBeNull();

    fireEvent.click(screen.getByLabelText("Maximize"));
    expect(document.querySelector(".caret-history-sidebar")).toBeNull();

    await act(async () => undefined);
    for (const request of Object.values(memoryClient))
      expect(request).not.toHaveBeenCalled();
  });

  it("sends a starter as the question", async () => {
    const fetchMock = vi.fn().mockResolvedValue(
      new Response('data: {"type":"done"}\n\n', {
        headers: { "Content-Type": "text/event-stream" },
      }),
    );
    vi.stubGlobal("fetch", fetchMock);
    renderPanel({}, chatOnly);
    fireEvent.click(screen.getByText(chatOnly.starters[1]));
    await waitFor(() => expect(fetchMock).toHaveBeenCalledTimes(1));
    expect(JSON.parse(fetchMock.mock.calls[0][1].body).prompt).toBe(
      chatOnly.starters[1],
    );
  });
});

describe("CaretPanel failed replies", () => {
  const texts = {
    reply_failed: "Réponse interrompue.",
    reply_failed_after_change: "Vérifiez la modification.",
  };
  const failed = (code: string): Response =>
    new Response(
      `data: {"type":"text_delta","messageId":"r","delta":"Let me look."}\n\ndata: {"type":"error","messageId":"r","code":"${code}","error":"I couldn't finish this answer."}\n\ndata: {"type":"done"}\n\n`,
      { headers: { "Content-Type": "text/event-stream" } },
    );
  const renderInFrench = (): void => {
    useCaretStore.getState().newTab();
    renderPanel({ replyFailures: { texts, tryAgain: "Réessayer" } });
  };
  const ask = (prompt: string): void => {
    fireEvent.change(screen.getByLabelText("Message Caret"), {
      target: { value: prompt },
    });
    fireEvent.click(screen.getByRole("button", { name: "Send message" }));
  };

  it("says it in the host's language and asks the same question again once", async () => {
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(failed("reply_failed"))
      .mockResolvedValue(
        new Response(
          'data: {"type":"text_delta","messageId":"r2","delta":"Two tasks."}\n\ndata: {"type":"done"}\n\n',
          { headers: { "Content-Type": "text/event-stream" } },
        ),
      );
    vi.stubGlobal("fetch", fetchMock);
    renderInFrench();
    ask("Which tasks are late?");

    await screen.findByText(texts.reply_failed);
    expect(screen.getByText("Let me look.")).not.toBeNull();
    expect(screen.queryByText(/couldn't finish/)).toBeNull();
    const again = screen.getByRole("button", { name: "Réessayer" });
    fireEvent.click(again);
    fireEvent.click(again);

    await screen.findByText("Two tasks.");
    expect(fetchMock).toHaveBeenCalledTimes(2);
    expect(JSON.parse(fetchMock.mock.calls[1][1].body).prompt).toBe(
      "Which tasks are late?",
    );
    expect(screen.queryByRole("button", { name: "Réessayer" })).toBeNull();
  });

  it("does not offer to ask again after a change", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(failed("reply_failed_after_change")),
    );
    renderInFrench();
    ask("Pin Tasks");

    await screen.findByText(texts.reply_failed_after_change);
    expect(screen.queryByRole("button", { name: "Réessayer" })).toBeNull();
  });

  it("offers it on a reopened chat", async () => {
    memoryClient.getChatMessages.mockResolvedValue({
      messages: [
        { role: "user", content: "Which tasks are late?" },
        {
          role: "assistant",
          content: "I couldn't finish this answer.",
          blocksJson:
            '[{"type":"notice","code":"reply_failed","content":"I couldn\'t finish this answer."}]',
        },
      ],
    });
    renderPanel();

    await screen.findByText("I couldn't finish this answer.");
    expect(screen.getByRole("button", { name: "Try again" })).not.toBeNull();
  });
});

describe("CaretPanel approved actions", () => {
  it("says that the action is done in two whole sentences", async () => {
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(
        new Response(
          'data: {"type":"tool_call","messageId":"r","blockId":"call-1","name":"flow.create_task","input":{"title":"Count the cups"},"requiresApproval":true}\n\ndata: {"type":"done"}\n\n',
          { headers: { "Content-Type": "text/event-stream" } },
        ),
      )
      .mockResolvedValue(
        Response.json({
          tool_call_id: "call-1",
          name: "flow.create_task",
          status: "success",
          executed: true,
          message: "Tool executed successfully.",
        }),
      );
    vi.stubGlobal("fetch", fetchMock);
    useCaretStore.getState().newTab();
    renderPanel();
    fireEvent.change(screen.getByLabelText("Message Caret"), {
      target: { value: "Create a task" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Send message" }));

    fireEvent.click(await screen.findByRole("button", { name: /allow/i }));

    await screen.findByText("Done. The action is complete.");
  });
});

describe("CaretPanel history loading", () => {
  it("keeps a closed panel out of keyboard navigation and focuses the composer when opened", () => {
    useCaretStore.getState().close();
    render(<button>Page action</button>);
    const button = screen.getByRole("button", { name: "Page action" });
    button.focus();
    renderPanel();
    expect(document.activeElement).toBe(button);
    expect(
      screen.queryByRole("complementary", { name: "Caret AI assistant" }),
    ).toBeNull();
    act(() => useCaretStore.getState().open());
    expect(document.activeElement).toBe(
      screen.getByRole("textbox", { name: "Message Caret" }),
    );
  });
  it("keeps a prompt sent while the history request is in flight", async () => {
    renderPanel();

    const tabId = useCaretStore.getState().activeTabId;
    await waitFor(() =>
      expect(memoryClient.getChatMessages).toHaveBeenCalledTimes(1),
    );

    fireEvent.change(screen.getByLabelText("Message Caret"), {
      target: { value: "What changed this week?" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Send message" }));
    await waitFor(() => {
      const tab = useCaretStore
        .getState()
        .tabs.find((candidate) => candidate.id === tabId);
      expect(
        tab?.messages.some(
          (message) => message.content === "What changed this week?",
        ),
      ).toBe(true);
    });

    await act(async () => {
      resolveHistory?.({
        messages: [
          {
            role: "user",
            content: "Previous question about revenue",
            createdAt: "2026-09-18T10:00:00.000Z",
          },
          {
            role: "assistant",
            content: "Previous answer about revenue",
            createdAt: "2026-09-18T10:00:05.000Z",
          },
        ],
      });
    });

    const tab = useCaretStore
      .getState()
      .tabs.find((candidate) => candidate.id === tabId);
    expect(
      tab?.messages.some(
        (message) => message.content === "What changed this week?",
      ),
    ).toBe(true);
    expect(
      tab?.messages.some(
        (message) => message.content === "Previous answer about revenue",
      ),
    ).toBe(false);
    expect(tab?.isLoaded).toBe(true);
    // Marking the tab loaded must stop the effect from refetching the history.
    expect(memoryClient.getChatMessages).toHaveBeenCalledTimes(1);
  });

  it("surfaces a failed history request and retries it from the history view", async () => {
    memoryClient.listChats.mockReset();
    memoryClient.listChats.mockRejectedValueOnce(
      new Error("history service unavailable"),
    );
    memoryClient.listChats.mockResolvedValueOnce({
      chats: [
        {
          id: "chat-2",
          title: "Recovered chat",
          updatedAt: "2026-09-20T10:00:00.000Z",
        },
      ],
    });
    memoryClient.getChatMessages.mockResolvedValue({ messages: [] });
    useCaretUIStore.getState().setView("history");

    renderPanel();

    await waitFor(() =>
      expect(screen.getByRole("alert").textContent).toContain(
        "Unable to load saved chats.",
      ),
    );
    expect(screen.queryByText("No saved chats yet.")).toBeNull();

    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    await waitFor(() =>
      expect(screen.getByText("Recovered chat")).not.toBeNull(),
    );
  });
});
