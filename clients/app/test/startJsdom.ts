/**
 * Loads the page for test files that open with `@vitest-environment
 * jsdom-at-run`, and does nothing for the rest. `setup.ts` imports it first:
 * the testing library looks for a page as soon as it is loaded.
 */
const { startJsdom } = globalThis as { startJsdom?: () => Promise<void> };
await startJsdom?.();

export {};
