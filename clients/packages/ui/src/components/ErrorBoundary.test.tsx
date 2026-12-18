import React, { lazy, Suspense } from "react";
import {
  render,
  screen,
  act,
  cleanup,
  fireEvent,
  waitFor,
} from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  ErrorBoundary,
  isDynamicImportError,
  recoverFromDynamicImportError,
} from "./ErrorBoundary";

describe("isDynamicImportError", () => {
  it("detects Vite dynamic import fetch failures", () => {
    expect(
      isDynamicImportError(
        new Error(
          "Failed to fetch dynamically imported module: https://dash.rtylr.com/assets/Account-Bu2-9eGC.js",
        ),
      ),
    ).toBe(true);
  });

  it("detects common chunk load failures", () => {
    expect(isDynamicImportError(new Error("Loading chunk 42 failed."))).toBe(
      true,
    );
    expect(
      isDynamicImportError(
        new Error("ChunkLoadError: Loading chunk settings failed."),
      ),
    ).toBe(true);
  });

  it("detects Safari being given the web page instead of a script", () => {
    expect(
      isDynamicImportError(
        new TypeError("'text/html' is not a valid JavaScript MIME type."),
      ),
    ).toBe(true);
  });

  it("detects a style sheet that did not load", () => {
    expect(
      isDynamicImportError(
        new Error("Unable to preload CSS for /assets/Account-Bu2-9eGC.css"),
      ),
    ).toBe(true);
  });

  it("ignores ordinary runtime errors", () => {
    expect(
      isDynamicImportError(new Error("Cannot read properties of undefined")),
    ).toBe(false);
  });
});

afterEach(() => {
  cleanup();
  window.sessionStorage.clear();
  document.head.innerHTML = "";
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe("dynamic import recovery", () => {
  it("keeps the reload guard while a lazy page is pending and after it fails", async () => {
    const key = `${window.location.origin}${window.location.pathname}${window.location.search}`;
    const marker = JSON.stringify({ route: key, attemptedAt: Date.now() });
    window.sessionStorage.setItem("rtylr:dynamic-import-reload", marker);
    let rejectPage: (error: Error) => void = () => {
      throw new Error("Page was not initialized");
    };
    const page = new Promise<{ default: React.ComponentType }>((_, reject) => {
      rejectPage = reject;
    });
    const Page = lazy(() => page);
    const consoleError = vi
      .spyOn(console, "error")
      .mockImplementation(() => {});
    const onError = vi.fn();
    render(
      <ErrorBoundary onError={onError}>
        <Suspense fallback={<p>Loading page</p>}>
          <Page />
        </Suspense>
      </ErrorBoundary>,
    );
    expect(screen.getByText("Loading page")).toBeVisible();
    expect(window.sessionStorage.getItem("rtylr:dynamic-import-reload")).toBe(
      marker,
    );
    const error = new Error(
      "Failed to fetch dynamically imported module: /assets/page.js",
    );
    await act(async () => {
      rejectPage(error);
    });
    expect(onError).toHaveBeenCalledTimes(1);
    expect(screen.getByRole("alert")).toBeVisible();
    expect(recoverFromDynamicImportError(error)).toBe(false);
    expect(window.sessionStorage.getItem("rtylr:dynamic-import-reload")).toBe(
      marker,
    );
    consoleError.mockRestore();
  });

  it("re-enables recovery after the reload cooldown expires", async () => {
    const error = new Error(
      "Failed to fetch dynamically imported module: /assets/page.js",
    );
    const reload = vi
      .spyOn(window.location, "reload")
      .mockImplementation(() => {});
    const now = vi.spyOn(Date, "now").mockReturnValue(1_000_000);

    stubAssets({});
    expect(recoverFromDynamicImportError(error)).toBe(true);
    expect(recoverFromDynamicImportError(error)).toBe(false);
    await waitFor(() => expect(reload).toHaveBeenCalledTimes(1));

    now.mockReturnValue(1_060_000);
    expect(recoverFromDynamicImportError(error)).toBe(true);
    await waitFor(() => expect(reload).toHaveBeenCalledTimes(2));
  });

  it("re-arms recovery for route-only markers left by older app versions", async () => {
    const key = `${window.location.origin}${window.location.pathname}${window.location.search}`;
    const error = new Error(
      "Failed to fetch dynamically imported module: /assets/page.js",
    );
    const reload = vi
      .spyOn(window.location, "reload")
      .mockImplementation(() => {});
    stubAssets({});
    window.sessionStorage.setItem("rtylr:dynamic-import-reload", key);

    expect(recoverFromDynamicImportError(error)).toBe(true);
    const marker = JSON.parse(
      window.sessionStorage.getItem("rtylr:dynamic-import-reload") ?? "{}",
    ) as { route: string; attemptedAt: number };
    expect(marker.route).toBe(key);
    expect(marker.attemptedAt).toEqual(expect.any(Number));
    await waitFor(() => expect(reload).toHaveBeenCalledOnce());
  });
});

const SCRIPT = "application/javascript";
const WEB_PAGE = "text/html; charset=utf-8";

/**
 * The browser's store and the server behind it: `kept` gives the type of each
 * file the store holds. The server always has the right file.
 */
function stubAssets(kept: Record<string, string>) {
  const store = new Map(Object.entries(kept));
  const fetchMock = vi.fn(async (address: string, init?: RequestInit) => {
    const { pathname } = new URL(address);
    if (init?.cache === "reload" || !store.has(pathname))
      store.set(pathname, SCRIPT);
    return new Response("", {
      headers: { "Content-Type": store.get(pathname) ?? SCRIPT },
    });
  });
  vi.stubGlobal("fetch", fetchMock);
  const fetchedAgain = () =>
    fetchMock.mock.calls
      .filter(([, init]) => init?.cache === "reload")
      .map(([address]) => new URL(address).pathname)
      .sort();
  return { fetchMock, fetchedAgain, store };
}

function link(rel: string, href: string) {
  const element = document.createElement("link");
  element.rel = rel;
  element.href = href;
  document.head.append(element);
}

describe("files the browser keeps wrongly", () => {
  const error = new Error(
    `Failed to fetch dynamically imported module: ${window.location.origin}/assets/page.js`,
  );
  const stubReload = () =>
    vi.spyOn(window.location, "reload").mockImplementation(() => {});

  it("are fetched again before the reload, and good ones are left alone", async () => {
    link("modulepreload", "/assets/needed.js");
    link("modulepreload", "/assets/good.js");
    link("stylesheet", "/assets/page.css");
    const { store, fetchedAgain } = stubAssets({
      "/assets/page.js": WEB_PAGE,
      "/assets/needed.js": WEB_PAGE,
      "/assets/good.js": SCRIPT,
      "/assets/page.css": WEB_PAGE,
    });
    let keptAtReload: string[] = [];
    const reload = stubReload().mockImplementation(() => {
      keptAtReload = [...store.values()];
    });

    expect(recoverFromDynamicImportError(error)).toBe(true);
    await waitFor(() => expect(reload).toHaveBeenCalledOnce());

    expect(fetchedAgain()).toEqual([
      "/assets/needed.js",
      "/assets/page.css",
      "/assets/page.js",
    ]);
    expect(keptAtReload).not.toContain(WEB_PAGE);
  });

  it("are only looked for among this page's own scripts and styles", async () => {
    link("stylesheet", "https://fonts.example/assets/font.css");
    link("modulepreload", "https://cdn.example/assets/other.js");
    link("modulepreload", "/elsewhere/script.js");
    const { fetchMock } = stubAssets({});
    const reload = stubReload();

    recoverFromDynamicImportError(
      new Error(
        "Failed to fetch dynamically imported module: https://cdn.example/assets/page.js",
      ),
    );
    await waitFor(() => expect(reload).toHaveBeenCalledOnce());
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("do not hold the reload back when the server does not answer", async () => {
    vi.useFakeTimers();
    vi.stubGlobal(
      "fetch",
      vi.fn(() => new Promise(() => {})),
    );
    const reload = stubReload();

    recoverFromDynamicImportError(error);
    await vi.advanceTimersByTimeAsync(9_000);
    expect(reload).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1_000);
    expect(reload).toHaveBeenCalledOnce();
  });

  it("do not hold the reload back when every fetch fails", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(() => Promise.reject(new TypeError("Failed to fetch"))),
    );
    const reload = stubReload();
    recoverFromDynamicImportError(error);
    await waitFor(() => expect(reload).toHaveBeenCalledOnce());
  });

  it.each(["Reload", "Try again"])(
    "are fetched again by the %s button, also within a minute of the last reload",
    async (button) => {
      const { fetchedAgain } = stubAssets({ "/assets/page.js": WEB_PAGE });
      const reload = stubReload();
      vi.spyOn(console, "error").mockImplementation(() => {});
      window.sessionStorage.setItem(
        "rtylr:dynamic-import-reload",
        JSON.stringify({
          route: `${window.location.origin}${window.location.pathname}${window.location.search}`,
          attemptedAt: Date.now(),
        }),
      );
      const Page = (): React.JSX.Element => {
        throw error;
      };
      render(
        <ErrorBoundary>
          <Page />
        </ErrorBoundary>,
      );
      expect(screen.getByText("This page did not load")).toBeVisible();
      expect(reload).not.toHaveBeenCalled();

      fireEvent.click(screen.getByRole("button", { name: button }));
      fireEvent.click(screen.getByRole("button", { name: button }));
      await waitFor(() => expect(reload).toHaveBeenCalledOnce());
      expect(fetchedAgain()).toEqual(["/assets/page.js"]);
    },
  );
});
