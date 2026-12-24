const ASSETS_PATH = "/assets/";
const TIME_LIMIT_MS = 10_000;
const FETCHES_AT_ONCE = 6;

/** The address as one of this page's own scripts or styles, or undefined. */
function ownAsset(address: string): string | undefined {
  try {
    const url = new URL(address, window.location.href);
    const own =
      url.origin === window.location.origin &&
      url.pathname.startsWith(ASSETS_PATH) &&
      /\.(m?js|css)$/.test(url.pathname);
    return own ? url.href : undefined;
  } catch {
    return undefined;
  }
}

/** What the page asked for, newest first: the failed files are the last ones. */
function askedFor(): string[] {
  const links = document.querySelectorAll<HTMLLinkElement>(
    'link[rel="modulepreload"], link[rel="stylesheet"]',
  );
  return [
    ...performance.getEntriesByType("resource").map((entry) => entry.name),
    // The browser stops listing resources after 250, the links stay.
    ...Array.from(links, (link) => link.href),
  ].reverse();
}

async function holdsTheFile(
  url: string,
  cache: RequestCache,
  signal: AbortSignal,
): Promise<boolean> {
  const response = await fetch(url, { cache, signal });
  // Read to the end, or the browser does not keep the new answer.
  await response.arrayBuffer();
  const type = response.headers.get("Content-Type") ?? "";
  return response.ok && !type.includes("text/html");
}

/**
 * Replaces the page's scripts and styles that the browser keeps wrongly. A
 * file asked for while a release is still spreading is answered with the web
 * page, and the browser may keep that for hours, so a reload alone gets the
 * same wrong file. The file named in the error is always fetched again; the
 * others only when what is kept is not a script or style. Never rejects, and
 * ends within the time limit.
 */
export async function replaceWronglyKeptAssets(message: string): Promise<void> {
  const limit = new AbortController();
  let timer: number | undefined;
  const timeUp = new Promise<void>((resolve) => {
    timer = window.setTimeout(() => {
      limit.abort();
      resolve();
    }, TIME_LIMIT_MS);
  });

  const replaceAll = async (): Promise<void> => {
    const named = ownAsset(/\S*\/assets\/\S+/.exec(message)?.[0] ?? "");
    const assets = [named, ...askedFor().map(ownAsset)];
    const queue = [...new Set(assets)].filter((url) => url !== undefined);
    const work = async (): Promise<void> => {
      for (
        let url = queue.shift();
        url && !limit.signal.aborted;
        url = queue.shift()
      ) {
        try {
          const good =
            url !== named &&
            (await holdsTheFile(url, "force-cache", limit.signal));
          if (!good) await holdsTheFile(url, "reload", limit.signal);
        } catch {
          // One file that cannot be fetched must not stop the others.
        }
      }
    };
    await Promise.all(Array.from({ length: FETCHES_AT_ONCE }, work));
  };

  try {
    await Promise.race([replaceAll(), timeUp]);
  } catch {
    // The page is reloaded whatever happened here.
  } finally {
    window.clearTimeout(timer);
  }
}
