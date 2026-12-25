#!/usr/bin/env node
/**
 * Tells IndexNow (Bing, and through Bing's index the assistants that read
 * it) which URLs exist, so they are fetched now instead of whenever a
 * crawler next comes by.
 *
 * The release runs it after every landing deploy: the landing target in
 * `.github/deploy-targets.json` names it as its `post_deploy_script`. It can
 * also be run by hand once a deploy has gone live:
 *
 *   pnpm --filter @rtylr/landing indexnow
 *
 * It submits the LIVE sitemap, not the local build, on purpose: submitting a
 * URL that is not deployed yet teaches the index a 404.
 *
 * A deploy reports success a little before the new sitemap is served, so when
 * a build is on disk (as it is in the release) the script waits until the
 * live sitemap lists every address that build has. Without that wait a
 * release submits the previous release's pages and leaves out its own new
 * ones. If they never appear it submits what is live and exits with an
 * error, so the gap shows on the release instead of passing quietly.
 *
 * The key is not a secret. IndexNow proves ownership by fetching
 * https://rtylr.com/<key>.txt and comparing it with the key sent here, so
 * the same value is public by design in `public/<key>.txt`.
 */

import { existsSync, readdirSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

import { batches, locs, waitForLive } from './indexnow-lib.mjs';

const BUILD = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../dist/landing');
const ATTEMPTS = 16;
const DELAY_MS = 15000;

const HOST = 'rtylr.com';
const KEY = '3b4ae616cc7155b4706285a759c12363';
const ENDPOINT = 'https://api.indexnow.org/indexnow';

const fetchText = async (url) => {
  const res = await fetch(url);
  if (!res.ok) throw new Error(`${url} answered ${res.status}`);
  return res.text();
};

/** The addresses in the build on disk, or none when nothing has been built. */
const builtUrls = () => {
  if (!existsSync(BUILD)) return [];
  return readdirSync(BUILD)
    .filter((name) => /^sitemap-\d+\.xml$/.test(name))
    .flatMap((name) => locs(readFileSync(path.join(BUILD, name), 'utf8')));
};

const liveUrls = async () => {
  const index = locs(await fetchText(`https://${HOST}/sitemap.xml`));
  return (await Promise.all(index.map(fetchText))).flatMap(locs);
};

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

const main = async () => {
  const keyLocation = `https://${HOST}/${KEY}.txt`;
  const served = (await fetchText(keyLocation)).trim();
  if (served !== KEY) throw new Error(`${keyLocation} does not serve the key, so the submission would be rejected`);

  const { urls: urlList, missing } = await waitForLive({
    expected: builtUrls(),
    readLive: liveUrls,
    attempts: ATTEMPTS,
    delayMs: DELAY_MS,
    sleep,
  });
  if (urlList.length === 0) throw new Error('the live sitemap lists no URLs');

  for (const batch of batches(urlList)) {
    const res = await fetch(ENDPOINT, {
      method: 'POST',
      headers: { 'content-type': 'application/json; charset=utf-8' },
      body: JSON.stringify({ host: HOST, key: KEY, keyLocation, urlList: batch }),
    });
    if (!res.ok) throw new Error(`IndexNow answered ${res.status}: ${await res.text()}`);
    process.stdout.write(`[indexnow] ${batch.length} URLs submitted, answer ${res.status}\n`);
  }
  if (missing.length > 0) {
    throw new Error(
      `${missing.length} built URLs were not live after ${(ATTEMPTS * DELAY_MS) / 60000} minutes and were left out, starting with ${missing[0]}`
    );
  }
};

main().catch((error) => {
  process.stderr.write(`[indexnow] ${error.message}\n`);
  process.exit(1);
});
