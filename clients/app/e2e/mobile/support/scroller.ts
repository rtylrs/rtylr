import type { Locator } from '@playwright/test';

/**
 * The box a screen scrolls in, found from something inside it. Many screens
 * scroll in a box inside `<main>`, which `expectNoHorizontalOverflow` only
 * measures when it is handed that box as `container`.
 */
export const scrollerOf = (inside: Locator): Locator =>
  inside.locator('xpath=ancestor::div[contains(@class, "overflow-")][1]');
