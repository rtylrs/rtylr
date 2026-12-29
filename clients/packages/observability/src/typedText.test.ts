import {
  afterAll,
  afterEach,
  beforeAll,
  beforeEach,
  describe,
  expect,
  it,
  vi,
} from "vitest";
import { cleanTypedText } from "./typedText";

// The real Sentry with the network stubbed: what a report carries when the
// page works with text somebody typed.

const TYPED = "Basma owes 40 dollars";
const ENCODED = encodeURIComponent(TYPED);

interface SentReport {
  type?: string;
  message?: string;
  request?: { url?: string; headers?: Record<string, string> };
  exception?: {
    values: Array<{
      type?: string;
      value?: string;
      stacktrace?: { frames: Array<{ filename?: string }> };
    }>;
  };
  breadcrumbs?: Array<{
    category?: string;
    level?: string;
    message?: string;
    data?: Record<string, unknown>;
  }>;
  extra?: Record<string, unknown>;
}

let sent: string[];

async function start() {
  const { createSentryOptions, Sentry } = await import("./sentry");
  Sentry.init(
    createSentryOptions(
      { app: "portal" },
      "https://public@errors.example.com/1",
      "test",
      () => false,
    ),
  );
  return Sentry;
}

type Sdk = Awaited<ReturnType<typeof start>>;

/** Every report sent so far, and all of it as one text. */
async function readSent(
  sdk: Sdk,
): Promise<{ reports: SentReport[]; text: string }> {
  await sdk.flush(2000);
  const reports = sent
    .map((body) => body.split("\n"))
    .filter((lines) => lines[1]?.includes('"type":"event"'))
    .map((lines) => JSON.parse(lines[2] ?? "{}") as SentReport);
  expect(reports.length).toBeGreaterThan(0);
  return { reports, text: sent.join("\n") };
}

function expectNoTypedText(text: string): void {
  for (const word of ["Basma", "owes", "dollars"]) {
    expect(text).not.toContain(word);
  }
}

/**
 * The error as a browser would throw it: this file comes from the site. Its own
 * path differs per machine, and one such as `C:/work` is no address of a page.
 * Only real steps name this file with a line and a column, so a line of the
 * message stays as it was typed.
 */
function thrownOnTheSite<T>(error: T): T {
  if (error instanceof Error) {
    error.stack = error.stack?.replace(
      /(?<=\(|\bat )[^()\n]*(?=typedText\.test\.ts:\d+:\d+)/g,
      "https://portal.rtylr.com/assets/",
    );
  }
  return error;
}

// Sentry hooks into the console and fetch once, so these stay for the whole file.
beforeAll(() => {
  vi.spyOn(console, "error").mockImplementation(() => undefined);
  vi.spyOn(console, "warn").mockImplementation(() => undefined);
  vi.stubGlobal(
    "fetch",
    vi.fn(async (_: RequestInfo | URL, init?: RequestInit) => {
      if (init?.body) sent.push(String(init.body));
      return new Response("{}", { status: 200 });
    }),
  );
});

afterAll(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

beforeEach(() => {
  sent = [];
  window.history.replaceState(null, "", "/crm/customers");
});

afterEach(async () => {
  const { Sentry } = await import("./sentry");
  await Sentry.close();
  // The steps outlive a client: they would travel with the next test's report.
  Sentry.getIsolationScope().clear();
  document.body.innerHTML = "";
  window.history.replaceState(null, "", "/");
});

describe("an error that quotes typed text", () => {
  it("keeps its name and its stack, not the text", async () => {
    const sdk = await start();
    class UploadError extends Error {
      override name = "UploadError";
    }
    sdk.captureException(
      thrownOnTheSite(
        Object.assign(new UploadError(`${TYPED} is too large`), {
          cause: new Error(TYPED),
        }),
      ),
    );

    const { reports, text } = await readSent(sdk);
    expectNoTypedText(text);
    const values = reports[0]?.exception?.values ?? [];
    expect(values.map(({ type }) => type)).toEqual(["Error", "UploadError"]);
    expect(values[1]?.stacktrace?.frames.length).toBeGreaterThan(0);
    expect(
      values[1]?.stacktrace?.frames.map(({ filename }) => filename).join(),
    ).toContain("typedText.test");
    expect(reports[0]?.request?.url).toContain("/crm/customers");
  });

  it("does not use the text as its name", async () => {
    const sdk = await start();
    sdk.captureException(Object.assign(new Error("x"), { name: TYPED }));
    expectNoTypedText((await readSent(sdk)).text);
  });

  it.each([
    ["a text", TYPED],
    ["an object", { title: TYPED }],
    ["an object holding an error", { title: TYPED, reason: new Error(TYPED) }],
    ["an object with typed keys", { [TYPED]: 1 }],
  ])("is clean when what was thrown is %s", async (_, thrown) => {
    const sdk = await start();
    sdk.captureException(thrown);
    expectNoTypedText((await readSent(sdk)).text);
  });
});

describe("a stack that repeats the message", () => {
  function failedParse(text: string): unknown {
    try {
      return JSON.parse(text);
    } catch (error) {
      return error;
    }
  }

  // Chromium puts the message on top of the stack, and Sentry reads its later
  // lines as steps of the stack when they look like one.
  it.each([
    ["at", new Error('Could not save "Lunch\nat Basma owes place"')],
    ["at, in a reply that is not JSON", failedParse("Basma\nat dollars")],
    ["a date", new Error("Could not save Lunch\nBasma owes 12/05")],
    ["a time", new Error("Could not save Lunch\nat Basma:10:30")],
    [
      "a link",
      new Error("Could not save Lunch\nBasma owes https://example.com/dollars"),
    ],
    ["a script", new Error("Could not save Lunch\nBasma owes dollars1.js")],
  ])("keeps only its real steps: %s", async (_, error) => {
    const sdk = await start();
    sdk.captureException(thrownOnTheSite(error));

    const { reports, text } = await readSent(sdk);
    expectNoTypedText(text);
    const frames = reports[0]?.exception?.values[0]?.stacktrace?.frames ?? [];
    expect(frames.map(({ filename }) => filename).join()).toContain(
      "typedText.test",
    );
  });

  it("keeps every kind of real step", () => {
    const frames = [
      { filename: "https://portal.rtylr.com/assets/a.js", lineno: 1, colno: 2 },
      { filename: "blob:https://portal.rtylr.com/1b2c", lineno: 1, colno: 2 },
      { filename: "chrome-extension://abc/a.js", lineno: 1, colno: 2 },
      { filename: "/assets/a.js", lineno: 1, colno: 2 },
      { filename: "<anonymous>", function: "Array.map" },
      { filename: "[native code]", function: "map" },
    ];
    const report = cleanTypedText({
      exception: { values: [{ type: "Error", stacktrace: { frames } }] },
    });
    expect(report.exception?.values?.[0]?.stacktrace?.frames).toEqual(frames);
  });
});

describe("a callback that throws", () => {
  it("does not send what it was called with", () => {
    // What Sentry adds for a listener or a timer. The test page never runs it.
    const report = cleanTypedText({
      exception: { values: [{ type: "Error", value: TYPED }] },
      extra: {
        appId: "crm",
        arguments: [
          { type: "click", target: `button[aria-label="Delete ${TYPED}"]` },
        ],
      },
    });
    expectNoTypedText(JSON.stringify(report));
    expect(report.extra?.appId).toBe("crm");
  });
});

describe("a message that says what went wrong", () => {
  function engineError(run: () => unknown): Error {
    try {
      run();
    } catch (error) {
      if (error instanceof Error) return error;
    }
    throw new Error("Nothing was thrown");
  }

  it.each([
    [
      engineError(() => (undefined as unknown as { a: string }).a),
      "Cannot read properties of undefined",
    ],
    [
      engineError(() => [1].map(TYPED as unknown as () => void)),
      "Not a function",
    ],
    [engineError(() => JSON.parse(TYPED)), "Invalid JSON"],
    [
      new Error(
        `Minified React error #31; visit https://react.dev/errors/31?args[]=${ENCODED} for the full message`,
      ),
      "Minified React error #31",
    ],
    [
      new Error("Request failed with status code 409"),
      "Request failed with status 409",
    ],
    [
      new TypeError(
        "Failed to fetch dynamically imported module: https://portal.rtylr.com/assets/Orders-a1b2.js",
      ),
      "Failed to load https://portal.rtylr.com/assets/Orders-a1b2.js",
    ],
    [
      new DOMException(
        `Failed to execute 'setItem' on 'Storage': Setting the value of '${TYPED}' exceeded the quota.`,
        "QuotaExceededError",
      ),
      "Failed to execute 'setItem' on 'Storage'",
    ],
  ])("still says it: %#", async (error, expected) => {
    const sdk = await start();
    sdk.captureException(error);
    const { reports, text } = await readSent(sdk);
    expectNoTypedText(text);
    expect(reports[0]?.exception?.values[0]?.value).toBe(expected);
  });

  it("stays whole when it is a listed message of ours, and only then", async () => {
    const sdk = await start();
    const ours = "A notification row could not be drawn";
    sdk.captureException(new RangeError(ours));
    sdk.captureException(new RangeError(`${ours}: ${TYPED}`));

    const { reports, text } = await readSent(sdk);
    expectNoTypedText(text);
    expect(reports.map(({ exception }) => exception?.values[0])).toEqual([
      expect.objectContaining({ type: "RangeError", value: ours }),
      expect.objectContaining({ type: "RangeError", value: "Message removed" }),
    ]);
  });

  it("stays whole when we wrote it for the report", async () => {
    const sdk = await start();
    sdk.captureMessage("AppGuard: missing effective access document", {
      extra: { appId: "crm" },
    });
    const { reports } = await readSent(sdk);
    expect(reports[0]?.message).toBe(
      "AppGuard: missing effective access document",
    );
    expect(reports[0]?.extra).toEqual({ appId: "crm" });
  });
});

describe("the steps before an error", () => {
  it("say that something was logged, not what", async () => {
    const sdk = await start();
    console.error(new TypeError(TYPED));
    console.warn("Could not save", TYPED, { title: TYPED });
    sdk.captureException(new Error("Later and unrelated"));

    const { reports, text } = await readSent(sdk);
    expectNoTypedText(text);
    const logged = reports[0]?.breadcrumbs?.filter(
      ({ category }) => category === "console",
    );
    expect(logged).toEqual([
      expect.objectContaining({
        level: "error",
        message: "TypeError: Message removed",
      }),
      expect.objectContaining({ level: "warning" }),
    ]);
  });

  it("say what was clicked without its label", async () => {
    const sdk = await start();
    document.body.innerHTML = `<button type="button" class="row" title="${TYPED}" aria-label="Delete ${TYPED}"></button>`;
    document.querySelector("button")?.click();
    // Sentry waits a moment before it notes a click, or does it at the next one.
    document.body.click();
    sdk.captureException(new Error("x"));

    const { reports, text } = await readSent(sdk);
    expectNoTypedText(text);
    const click = reports[0]?.breadcrumbs?.find(
      ({ category }) => category === "ui.click",
    );
    expect(click?.message).toBe('button.row[type="button"]');
  });

  it("keep the address of a page or a request without what was searched", async () => {
    const sdk = await start();
    window.history.pushState(
      null,
      "",
      `/crm/customers?search=${ENCODED}&page=2`,
    );
    await fetch(`/crm/v1/customers?search=${TYPED}&limit=20`);
    sdk.captureException(new Error("x"));

    const { reports, text } = await readSent(sdk);
    expectNoTypedText(text);
    expect(reports[0]?.request?.url).toMatch(
      /\/crm\/customers\?search=removed&page=removed$/,
    );
    const steps = reports[0]?.breadcrumbs ?? [];
    expect(
      steps
        .filter(({ category }) => category === "navigation")
        .map(({ data }) => data?.to),
    ).toContain("/crm/customers?search=removed&page=removed");
    expect(steps.find(({ category }) => category === "fetch")?.data).toEqual(
      expect.objectContaining({
        method: "GET",
        status_code: 200,
        url: "/crm/v1/customers?search=removed&limit=removed",
      }),
    );
  });
});
