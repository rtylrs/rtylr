import http from 'node:http';
import type { AddressInfo } from 'node:net';
import path from 'node:path';
import { test, expect } from '@playwright/test';
import { build, type Rollup } from 'vite';

/**
 * During a release a script can be asked for before it is everywhere. The host
 * then answers with the web page, which the browser may keep for hours, so a
 * plain reload gets the same wrong file again. This serves a small build that
 * way over a real server. It does not use the shared fixtures: they route
 * requests, and that turns the browser's own store off.
 */
const ROOT = path.resolve(import.meta.dirname, 'support/stale-script');
const KEPT_FOR_HOURS = 'public, max-age=14400';

let files: Map<string, string>;

test.beforeAll(async () => {
  const result = (await build({
    root: ROOT,
    configFile: false,
    logLevel: 'error',
    build: {
      write: false,
      rollupOptions: {
        output: {
          entryFileNames: 'assets/[name].js',
          chunkFileNames: 'assets/[name].js',
          assetFileNames: 'assets/[name].[ext]',
          manualChunks: (id) => (id.endsWith('shared.ts') ? 'shared' : undefined),
        },
      },
    },
  })) as Rollup.RollupOutput;
  files = new Map(
    result.output.map((file) => [
      `/${file.fileName}`,
      file.type === 'chunk' ? file.code : String(file.source),
    ])
  );
});

/** Answers the first request for each late file with the web page, then with the file. */
async function serve(late: readonly string[]) {
  const asked: string[] = [];
  const html = files.get('/index.html') ?? '';
  const server = http.createServer((req, res) => {
    const url = req.url ?? '/';
    const body = files.get(url);
    if (url.startsWith('/assets/')) asked.push(url);
    const missing =
      body === undefined || (late.includes(url) && asked.filter((u) => u === url).length === 1);
    if (url === '/' || missing) {
      const cache = url === '/' ? 'no-cache' : KEPT_FOR_HOURS;
      res.writeHead(200, { 'Content-Type': 'text/html', 'Cache-Control': cache }).end(html);
      return;
    }
    const type = url.endsWith('.css') ? 'text/css' : 'application/javascript';
    res.writeHead(200, { 'Content-Type': type, 'Cache-Control': KEPT_FOR_HOURS }).end(body);
  });
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  return {
    url: `http://127.0.0.1:${(server.address() as AddressInfo).port}/`,
    asked,
    close: () => new Promise((resolve) => server.close(resolve)),
  };
}

for (const [name, late] of [
  ['its script was', ['/assets/Page.js']],
  ['a script it needs was', ['/assets/shared.js']],
  ['its script and style were', ['/assets/Page.js', '/assets/Page.css']],
] as const) {
  test(`a page opens again when ${name} kept as the web page`, async ({ page }) => {
    const site = await serve(late);
    try {
      let loads = 0;
      page.on('load', () => loads++);
      await page.goto(site.url);

      await expect(page.getByRole('heading', { name: 'The page opened' })).toBeVisible();
      await expect(page.getByRole('heading')).toHaveCSS('color', 'rgb(1, 2, 3)');
      for (const url of late) expect(site.asked.filter((u) => u === url)).toHaveLength(2);
      expect(loads).toBe(2);
    } finally {
      await page.close();
      await site.close();
    }
  });
}
