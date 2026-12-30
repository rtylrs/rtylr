#!/usr/bin/env node
/**
 * Serves finished builds the way Cloudflare Pages does, without an account, and
 * checks what each address answers. A missing file under /assets/ must answer
 * 404 and never be stored: Pages would otherwise send the home page in its
 * place, and a browser keeps that for hours as if it were the script.
 *
 * Usage: node scripts/check-missing-files.mjs <build folder> [<build folder> ...]
 */
import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { createServer } from 'node:net';
import path from 'node:path';
import { test } from 'node:test';

const START_LIMIT_MS = 300_000;
const windows = process.platform === 'win32';

// The version the release uses, so this checks what will really serve the build.
const release = readFileSync(
  path.resolve(import.meta.dirname, '../../.github/workflows/deploy-pages-release.yml'),
  'utf8'
);
const wranglerVersion = /WRANGLER_VERSION: (\d+\.\d+\.\d+)/.exec(release)?.[1];
assert.ok(wranglerVersion, 'deploy-pages-release.yml names no WRANGLER_VERSION');

function freePort() {
  return new Promise((resolve, reject) => {
    const probe = createServer();
    probe.once('error', reject);
    probe.listen(0, '127.0.0.1', () => {
      const { port } = probe.address();
      probe.close(() => resolve(port));
    });
  });
}

async function serve(folder) {
  const port = await freePort();
  const url = `http://127.0.0.1:${port}`;
  const child = spawn(
    `npx --yes wrangler@${wranglerVersion} pages dev "${folder}" --ip 127.0.0.1 --port ${port}`,
    {
      shell: true,
      detached: !windows,
      stdio: ['ignore', 'pipe', 'pipe'],
      env: { ...process.env, WRANGLER_SEND_METRICS: 'false' },
    }
  );
  let output = '';
  child.stdout.on('data', (chunk) => (output += chunk));
  child.stderr.on('data', (chunk) => (output += chunk));
  const stop = () => {
    if (child.exitCode !== null) return;
    // taskkill reports an error when one of the processes has just ended itself.
    if (windows) spawnSync('taskkill', ['/pid', String(child.pid), '/T', '/F']);
    else process.kill(-child.pid);
  };

  const deadline = Date.now() + START_LIMIT_MS;
  while (Date.now() < deadline && child.exitCode === null) {
    try {
      await fetch(url);
      return { url, stop };
    } catch {
      await new Promise((resolve) => setTimeout(resolve, 500));
    }
  }
  stop();
  throw new Error(`The local Pages server did not start:\n${output}`);
}

const folders = process.argv.slice(2).map((folder) => path.resolve(folder));
assert.ok(folders.length > 0, 'Name at least one build folder');

for (const folder of folders) {
  test(path.relative(process.cwd(), folder), async (t) => {
    const read = (file) => readFileSync(path.join(folder, file));
    const homePage = read('index.html').toString();
    const server = await serve(folder);
    t.after(server.stop);
    const ask = (address) => fetch(server.url + address, { redirect: 'manual' });

    await t.test('a missing file under /assets/ answers 404 and is not stored', async () => {
      for (const address of [
        '/assets/does-not-exist.js',
        '/assets/does-not-exist.css',
        '/assets/deeper/does-not-exist.woff2',
      ]) {
        const answer = await ask(address);
        assert.equal(answer.status, 404, address);
        assert.equal(answer.headers.get('cache-control'), 'no-store', address);
        assert.notEqual(await answer.text(), homePage, address);
      }
    });

    await t.test('the scripts and styles of the home page are served unchanged', async () => {
      const files = [...homePage.matchAll(/(?:src|href)="(\/assets\/[^"]+)"/g)].map((m) => m[1]);
      assert.ok(files.length > 0, 'the home page names no file');
      for (const address of new Set(files)) {
        const answer = await ask(address);
        assert.equal(answer.status, 200, address);
        assert.match(answer.headers.get('content-type'), /javascript|css/, address);
        assert.match(answer.headers.get('cache-control'), /must-revalidate/, address);
        assert.ok(Buffer.from(await answer.arrayBuffer()).equals(read(address)), address);
      }
    });

    await t.test('a deep link opens the app', async () => {
      for (const address of ['/', '/some/deep/link?tab=1', '/assets', '/not.a.page']) {
        const answer = await ask(address);
        assert.equal(answer.status, 200, address);
        assert.equal(await answer.text(), homePage, address);
      }
    });

    await t.test('service workers, manifests and icons are served unchanged', async () => {
      const files = readdirSync(folder, { withFileTypes: true })
        .filter((entry) => entry.isFile() && !/^[_.]|\.html$/.test(entry.name))
        .map((entry) => entry.name);
      assert.ok(files.length > 0, 'the build has no such file');
      for (const file of files) {
        const answer = await ask(`/${file}`);
        assert.equal(answer.status, 200, file);
        assert.ok(Buffer.from(await answer.arrayBuffer()).equals(read(file)), file);
      }
    });

    const rules = existsSync(path.join(folder, '_redirects'))
      ? read('_redirects')
          .toString()
          .split(/\r?\n/)
          .filter((line) => line.startsWith('/'))
      : [];
    await t.test(`its ${rules.length} redirect rules still work`, async () => {
      for (const rule of rules) {
        const [from, to, status] = rule.split(/\s+/);
        const fill = (address) => address.replace(/:(token|slug)/g, 'my-cafe');
        const answer = await ask(fill(from));
        assert.equal(answer.status, Number(status), from);
        if (status === '302') {
          assert.equal(answer.headers.get('location'), fill(to), from);
        } else if (existsSync(path.join(folder, to))) {
          assert.ok(Buffer.from(await answer.arrayBuffer()).equals(read(to)), from);
        }
      }
    });
  });
}
