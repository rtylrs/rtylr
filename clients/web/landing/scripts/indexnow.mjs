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
 * It reads the LIVE sitemap, not the local build, on purpose: submitting a
 * URL that is not deployed yet teaches the index a 404.
 *
 * The key is not a secret. IndexNow proves ownership by fetching
 * https://rtylr.com/<key>.txt and comparing it with the key sent here, so
 * the same value is public by design in `public/<key>.txt`.
 */

const HOST = 'rtylr.com';
const KEY = '3b4ae616cc7155b4706285a759c12363';
const ENDPOINT = 'https://api.indexnow.org/indexnow';

const fetchText = async (url) => {
  const res = await fetch(url);
  if (!res.ok) throw new Error(`${url} answered ${res.status}`);
  return res.text();
};

const locs = (xml) => [...xml.matchAll(/<loc>([^<]+)<\/loc>/g)].map((m) => m[1]);

const main = async () => {
  const keyLocation = `https://${HOST}/${KEY}.txt`;
  const served = (await fetchText(keyLocation)).trim();
  if (served !== KEY) throw new Error(`${keyLocation} does not serve the key, so the submission would be rejected`);

  const index = locs(await fetchText(`https://${HOST}/sitemap.xml`));
  const urlList = (await Promise.all(index.map(fetchText))).flatMap(locs);
  if (urlList.length === 0) throw new Error('the live sitemap lists no URLs');

  const res = await fetch(ENDPOINT, {
    method: 'POST',
    headers: { 'content-type': 'application/json; charset=utf-8' },
    body: JSON.stringify({ host: HOST, key: KEY, keyLocation, urlList }),
  });
  if (!res.ok) throw new Error(`IndexNow answered ${res.status}: ${await res.text()}`);
  process.stdout.write(`[indexnow] ${urlList.length} URLs submitted, answer ${res.status}\n`);
};

main().catch((error) => {
  process.stderr.write(`[indexnow] ${error.message}\n`);
  process.exit(1);
});
