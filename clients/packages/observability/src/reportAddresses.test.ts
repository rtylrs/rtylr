import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

// The real libraries, with the network stubbed: what leaves the browser from a
// page whose address is a key.

const KEY = "a1B2c3D4e5F6g7H8made_up";
const EMAIL = "basma@example.com";

let sent: Array<{ url: string; body: string }>;

/** PostHog may send `data=<base64>`. */
function readBody(body: unknown): string {
  const text = String(body ?? "");
  const data = new URLSearchParams(text).get("data");
  return data ? atob(data) : text;
}

function openPage(path: string, referrer = ""): void {
  window.history.replaceState(null, "", path);
  Object.defineProperty(document, "referrer", {
    value: referrer,
    configurable: true,
  });
}

beforeEach(() => {
  vi.resetModules();
  localStorage.clear();
  sessionStorage.clear();
  sent = [];
  vi.stubGlobal(
    "fetch",
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      sent.push({ url: String(input), body: readBody(init?.body) });
      return new Response("{}", { status: 200 });
    }),
  );
});

afterEach(() => {
  vi.unstubAllGlobals();
  openPage("/");
});

describe("page views", () => {
  it("leave without keys and emails", async () => {
    openPage(
      `/invite/${KEY}?email=${encodeURIComponent(EMAIL)}`,
      `https://auth.rtylr.com/password-reset/confirm?token=${KEY}`,
    );
    const { createPostHogOptions, posthog } = await import("./posthog");
    const analytics = posthog.init(
      "phc_made_up",
      {
        ...createPostHogOptions({ app: "auth" }),
        disable_compression: true,
        // A test browser counts as a robot, and robots are not counted.
        opt_out_useragent_filter: true,
      },
      "made_up",
    );
    analytics.opt_in_capturing({ captureEventName: false });
    analytics.capture("$pageview", {}, { send_instantly: true });
    analytics.capture("link_opened", {
      $external_click_url: `/verify?token=${KEY}`,
    });
    analytics.capture(
      "$pageleave",
      { [`/t/${KEY}`]: 1 },
      { send_instantly: true },
    );

    await vi.waitFor(
      () =>
        expect(sent.map(({ body }) => body).join()).toContain('"link_opened"'),
      { timeout: 8000 },
    );
    const everything = sent.map(({ url, body }) => url + body).join("\n");
    expect(everything).toContain("/invite/removed");
    expect(everything).toContain("$session_entry_url");
    expect(everything).not.toContain("/flags/");
    expect(everything).toContain("confirm?token=removed");
    expect(everything).not.toContain(KEY);
    expect(everything).not.toContain("basma");
  }, 10_000);
});

describe("what PostHog can switch on from its website", () => {
  it("neither opens its chat nor sends logs", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
        sent.push({ url: String(input), body: readBody(init?.body) });
        return Response.json({
          conversations: { enabled: true, token: "made_up" },
          logs: { captureConsoleLogs: true },
        });
      }),
    );
    openPage(`/invite/${KEY}`);
    const { createPostHogOptions, posthog } = await import("./posthog");
    const openChat = vi.fn();
    Object.assign(
      (window as unknown as { __PosthogExtensions__: object })
        .__PosthogExtensions__,
      { initConversations: openChat },
    );
    const analytics = posthog.init(
      "phc_made_up",
      {
        ...createPostHogOptions({ app: "auth" }),
        disable_compression: true,
        opt_out_useragent_filter: true,
      },
      "switched_on",
    );
    analytics.opt_in_capturing({ captureEventName: false });
    await vi.waitFor(() =>
      expect(sent.some(({ url }) => url.includes("/config"))).toBe(true),
    );
    analytics.captureLog({ body: "Opened the page" });
    analytics.capture("after_the_log", {});
    await vi.waitFor(
      () =>
        expect(sent.map(({ body }) => body).join()).toContain("after_the_log"),
      { timeout: 8000 },
    );

    expect(openChat).not.toHaveBeenCalled();
    expect(sent.filter(({ url }) => url.includes("/logs"))).toEqual([]);
    expect(sent.map(({ body }) => body).join()).not.toContain(KEY);
  }, 10_000);
});

describe("error reports", () => {
  it("leave without keys and emails", async () => {
    openPage(`/invite/${KEY}`, `https://auth.rtylr.com/verify?email=${EMAIL}`);
    const { createSentryOptions, Sentry } = await import("./sentry");
    Sentry.init(
      createSentryOptions(
        { app: "auth" },
        "https://public@errors.example.com/1",
        "test",
        () => true,
      ),
    );
    window.history.pushState(null, "", `/password-reset/confirm?token=${KEY}`);
    Sentry.addBreadcrumb({
      message: `Opened /verify/${KEY}`,
      data: { to: `/t/${KEY}` },
    });
    Sentry.captureException(
      new Error(`Failed to fetch https://auth.rtylr.com/invite/${KEY}`),
    );
    Sentry.captureMessage(
      `Failed to fetch https://auth.rtylr.com/invite/${KEY}`,
    );
    Sentry.captureEvent({
      type: "transaction",
      transaction: `/invite/${KEY}`,
      start_timestamp: 1,
      timestamp: 2,
      contexts: {
        trace: { trace_id: "a".repeat(32), span_id: "b".repeat(16) },
      },
      spans: [
        {
          trace_id: "a".repeat(32),
          span_id: "c".repeat(16),
          start_timestamp: 1,
          description: `GET /invite/${KEY}`,
          data: { "url.full": `https://auth.rtylr.com/verify?token=${KEY}` },
        },
      ],
    });
    await Sentry.flush(2000);

    const everything = sent.map(({ body }) => body).join("\n");
    expect(everything).toContain('"type":"event"');
    expect(everything).toContain('"type":"transaction"');
    expect(everything).toContain(
      "Failed to fetch https://auth.rtylr.com/invite/removed",
    );
    expect(everything).toContain('"category":"navigation"');
    expect(everything).toContain("verify?email=removed");
    expect(everything).not.toContain(KEY);
    expect(everything).not.toContain("basma");
    await Sentry.close();
  });

  it("keep no key in a breadcrumb while they wait", async () => {
    const { createSentryOptions } = await import("./sentry");
    const options = createSentryOptions({ app: "auth" }, "", "test");
    const crumb = {
      category: "navigation",
      message: `/verify/${KEY}`,
      data: { from: `/invite/${KEY}`, to: "/", attempt: 2 },
    };
    expect(options?.beforeBreadcrumb?.(crumb)).toEqual({
      category: "navigation",
      message: "/verify/removed",
      data: { from: "/invite/removed", to: "/", attempt: 2 },
    });
  });
});
