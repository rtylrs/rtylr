/**
 * The parts of the IndexNow notifier that can be tested without a network.
 */

/** Every address a sitemap file lists. */
export const locs = (xml) => [...xml.matchAll(/<loc>([^<]+)<\/loc>/g)].map((m) => m[1]);

/**
 * Reads the live address list until it holds every address the build that was
 * just deployed expects, then returns it.
 *
 * A deploy reports success a little before the new sitemap is the one being
 * served. Read straight away, the live sitemap is still the previous one, so
 * the pages a release adds are the very ones left out of its submission.
 *
 * Gives up after `attempts` reads and returns what is live, with the expected
 * addresses that never appeared in `missing`, so the caller can still submit
 * the pages that do exist and report the rest.
 */
export const waitForLive = async ({ expected, readLive, attempts, delayMs, sleep }) => {
  let urls = [];
  let missing = expected;
  for (let attempt = 1; attempt <= attempts; attempt += 1) {
    urls = await readLive();
    const live = new Set(urls);
    missing = expected.filter((url) => !live.has(url));
    if (missing.length === 0) break;
    if (attempt < attempts) await sleep(delayMs);
  }
  return { urls, missing };
};
