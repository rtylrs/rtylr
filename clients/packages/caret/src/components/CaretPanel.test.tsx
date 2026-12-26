import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
  act,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import CaretPanel from "./CaretPanel";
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

function renderPanel(host: CaretHost = {}): void {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  render(
    <QueryClientProvider client={queryClient}>
      <CaretHostProvider value={host}>
        <CaretPanel appId="dash" userId={1} apiBaseUrl="http://127.0.0.1:9" />
      </CaretHostProvider>
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  vi.clearAllMocks();
  useCaretUIStore.setState({ view: "chat" });
  useCaretSettingsStore.setState({ voiceEnabled: false, mode: "ask" });
  memoryClient.listChats.mockResolvedValue({ chats: [] });
  memoryClient.listProjects.mockResolvedValue({ projects: [] });
  memoryClient.getChatMessages.mockResolvedValue({ messages: [] });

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

describe("CaretPanel history loading", () => {
  it("RUN-15: asks about a synthetic till session", async () => {
    const question = "How much did we pay Example Supplies from the till in session 42?";
    const request = vi.fn(async () => new Response(null, { status: 503 }));
    vi.stubGlobal("fetch", request);
    renderPanel();
    await waitFor(() => expect(memoryClient.getChatMessages).toHaveBeenCalled());
    const panel = screen.getByRole("complementary", { name: "Caret AI assistant" });
    console.info("Attempting:", question);
    await waitFor(() => {
      const input = panel.querySelector('textarea, input[type="text"], [contenteditable="true"], [role="textbox"]');
      expect(input, "No question composer in the open Caret chat").not.toBeNull();
    });
    const input = screen.getByRole("textbox");
    fireEvent.change(input, { target: { value: question } });
    fireEvent.keyDown(input, { key: "Enter", code: "Enter" });
    await waitFor(() => expect(JSON.stringify(request.mock.calls)).toContain(question));
  });

  it("keeps a closed panel out of keyboard navigation and exposes it when opened", () => {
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
    expect(
      screen.getByRole("complementary", { name: "Caret AI assistant" }),
    ).not.toBeNull();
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
