import { join } from 'node:path';
import { build, createLogger, createServer, type ViteDevServer } from 'vite';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { buildGuide, contentDir } from '../../../packages/guide/node/build.ts';
import { guideContent } from '../../../packages/guide/vite.ts';

vi.mock('../../../packages/guide/node/build.ts', async () => {
  const { normalize } = await import('node:path');
  // The real folder uses the separator of the system, a backslash on Windows.
  return { contentDir: normalize('/guide/content'), buildGuide: vi.fn() };
});

const topicFile = join(contentDir, 'en/hub/account/index.md');
const logger = createLogger('silent');
const error = vi.spyOn(logger, 'error');

function startServer(): Promise<ViteDevServer> {
  return createServer({
    configFile: false,
    root: import.meta.dirname,
    customLogger: logger,
    plugins: [guideContent()],
    optimizeDeps: { noDiscovery: true },
    server: { middlewareMode: true, ws: false },
  });
}

let server: ViteDevServer | undefined;
beforeEach(() => {
  error.mockClear();
  vi.mocked(buildGuide).mockReset().mockReturnValue({ errors: [], warnings: [] });
});
afterEach(async () => {
  await server?.close();
  server = undefined;
});

describe('guideContent', () => {
  it('logs a topic file that cannot be read while editing and rebuilds on the next change', async () => {
    server = await startServer();
    const { watcher } = server;
    vi.mocked(buildGuide)
      .mockClear()
      .mockImplementationOnce(() => {
        throw new Error('ENOENT: no such file');
      });

    expect(() => watcher.emit('all', 'change', topicFile)).not.toThrow();
    expect(error).toHaveBeenCalledExactlyOnceWith(expect.stringContaining('ENOENT: no such file'));

    watcher.emit('all', 'change', topicFile);
    expect(buildGuide).toHaveBeenCalledTimes(2);
    expect(error).toHaveBeenCalledTimes(1);
  });

  it('logs content errors while editing', async () => {
    server = await startServer();
    vi.mocked(buildGuide).mockReturnValue({ errors: ['en/hub/x.md: no title'], warnings: [] });

    server.watcher.emit('all', 'change', topicFile);

    expect(error).toHaveBeenCalledExactlyOnceWith(expect.stringContaining('en/hub/x.md: no title'));
  });

  it.each([
    [
      'has content errors',
      () => ({ errors: ['en/hub/x.md: no title'], warnings: [] }),
      'en/hub/x.md: no title',
    ],
    [
      'cannot be read',
      () => {
        throw new Error('ENOENT: no such file');
      },
      'ENOENT: no such file',
    ],
  ])('fails a build when a topic file %s', async (_case, result, message) => {
    vi.mocked(buildGuide).mockImplementation(result);

    await expect(
      build({
        configFile: false,
        root: import.meta.dirname,
        logLevel: 'silent',
        plugins: [guideContent()],
        build: { write: false, rollupOptions: { input: 'virtual:none' } },
      })
    ).rejects.toThrow(message);
  });
});
