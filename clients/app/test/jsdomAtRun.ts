import { builtinEnvironments } from 'vitest/runtime';
import type { Environment, EnvironmentReturn } from 'vitest/runtime';

/**
 * Vitest's own jsdom, loaded a moment later.
 *
 * Vitest gives a worker 60 seconds to report that it started, a limit no
 * setting changes, and loads the page environment within it. jsdom is over 900
 * files. On a busy laptop reading them can take longer than that, and then
 * the test file never runs. So the worker starts without a page, and
 * `startJsdom.ts` asks for it as the first step of the test file, where the
 * limit does not apply.
 */
export default {
  name: 'jsdom-at-run',
  viteEnvironment: 'client',
  setup(global, options) {
    let page: EnvironmentReturn | undefined;
    global.startJsdom = async (): Promise<void> => {
      page = await builtinEnvironments.jsdom.setup(global, options);
    };
    return {
      async teardown(target) {
        await page?.teardown(target);
        delete target.startJsdom;
      },
    };
  },
} satisfies Environment;
