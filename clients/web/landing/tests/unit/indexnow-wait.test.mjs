import { describe, it } from 'node:test';
import assert from 'node:assert/strict';

import { batches, locs, MAX_URLS, waitForLive } from '../../scripts/indexnow-lib.mjs';

const OLD = ['https://rtylr.com/', 'https://rtylr.com/pos/'];
const NEW = [...OLD, 'https://rtylr.com/fr/', 'https://rtylr.com/fr/pos/'];

// One read per entry, the last one repeating: what a deploy that takes two
// reads to go live looks like from outside.
const reader = (...answers) => {
  let calls = 0;
  const readLive = async () => answers[Math.min(calls++, answers.length - 1)];
  return { readLive, calls: () => calls };
};
const noSleep = async () => {};

describe('locs', () => {
  it('lists the addresses in a sitemap file', () => {
    const xml = '<urlset><url><loc>https://rtylr.com/</loc></url><url><loc>https://rtylr.com/fr/</loc></url></urlset>';
    assert.deepEqual(locs(xml), ['https://rtylr.com/', 'https://rtylr.com/fr/']);
  });
});

describe('batches', () => {
  it('sends every address once and never more than one request takes', () => {
    const urls = Array.from({ length: MAX_URLS * 2 + 1 }, (_, i) => `https://rtylr.com/${i}/`);
    const sent = batches(urls);
    assert.deepEqual(sent.map((b) => b.length), [MAX_URLS, MAX_URLS, 1]);
    assert.deepEqual(sent.flat(), urls);
    assert.deepEqual(batches([]), []);
  });
});

describe('waitForLive', () => {
  // The release of 25 December 2026 added 47 French pages and submitted the
  // 91 addresses of the release before it, because it read the sitemap once.
  it('keeps reading until the pages the release added are live', async () => {
    const { readLive, calls } = reader(OLD, OLD, NEW);
    const result = await waitForLive({ expected: NEW, readLive, attempts: 5, delayMs: 0, sleep: noSleep });
    assert.deepEqual(result.urls, NEW);
    assert.deepEqual(result.missing, []);
    assert.equal(calls(), 3);
  });

  it('reads once when the deploy is already live', async () => {
    const { readLive, calls } = reader(NEW);
    await waitForLive({ expected: NEW, readLive, attempts: 5, delayMs: 0, sleep: noSleep });
    assert.equal(calls(), 1);
  });

  it('gives up after the allowed reads and names what never appeared', async () => {
    const { readLive, calls } = reader(OLD);
    const result = await waitForLive({ expected: NEW, readLive, attempts: 3, delayMs: 0, sleep: noSleep });
    assert.deepEqual(result.urls, OLD);
    assert.deepEqual(result.missing, ['https://rtylr.com/fr/', 'https://rtylr.com/fr/pos/']);
    assert.equal(calls(), 3);
  });

  it('pauses between reads and not after the last one', async () => {
    const pauses = [];
    const { readLive } = reader(OLD);
    await waitForLive({ expected: NEW, readLive, attempts: 3, delayMs: 15000, sleep: async (ms) => pauses.push(ms) });
    assert.deepEqual(pauses, [15000, 15000]);
  });

  it('submits a page that is live but no longer built without waiting for anything', async () => {
    const { readLive, calls } = reader(NEW);
    const result = await waitForLive({ expected: OLD, readLive, attempts: 5, delayMs: 0, sleep: noSleep });
    assert.deepEqual(result.urls, NEW);
    assert.equal(calls(), 1);
  });

  it('reads once when there is no build to compare against', async () => {
    const { readLive, calls } = reader(OLD);
    const result = await waitForLive({ expected: [], readLive, attempts: 5, delayMs: 0, sleep: noSleep });
    assert.deepEqual(result, { urls: OLD, missing: [] });
    assert.equal(calls(), 1);
  });
});
