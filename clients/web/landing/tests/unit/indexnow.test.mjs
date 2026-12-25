import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const script = readFileSync(path.join(ROOT, 'scripts/indexnow.mjs'), 'utf8');
const key = script.match(/const KEY = '([^']+)';/)?.[1];

// IndexNow accepts a submission only if https://rtylr.com/<key>.txt serves
// the same key the request carries. The two live in different files, so a
// rotated key that is changed in one place fails silently in production:
// the endpoint answers 403 and nothing is indexed.
// The release step may fail without failing the release, so a renamed script
// would only show as a warning nobody reads.
describe('the IndexNow release step', () => {
  it('names a script this package has', () => {
    const read = (file) => JSON.parse(readFileSync(path.join(ROOT, file), 'utf8'));
    const target = read('../../../.github/deploy-targets.json').find((t) => t.app === 'landing');
    assert.ok(target?.post_deploy_script, 'the landing target runs nothing after a deploy');
    assert.ok(read('package.json').scripts[target.post_deploy_script], target.post_deploy_script);
  });
});

describe('IndexNow key', () => {
  it('is a key the protocol accepts', () => {
    assert.match(key ?? '', /^[a-f0-9]{8,128}$/);
  });

  it('is served from the site root with the same value', () => {
    const file = path.join(ROOT, 'public', `${key}.txt`);
    assert.ok(existsSync(file), `public/${key}.txt is missing`);
    assert.equal(readFileSync(file, 'utf8').trim(), key);
  });
});
