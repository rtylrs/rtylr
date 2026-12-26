import type { Locator, Page } from '@playwright/test';
import { test, expect } from '../fixtures';
import { expectFitsViewport, expectNoHorizontalOverflow, expectTapTarget } from './support/checks';
import { ERP_LONG_PRODUCT_ID, ERP_URL, stubErpWorkspace, type ErpWorkspace } from './support/erp';
import { MOBILE_LANGUAGES } from './support/session';
import { expectNoUnstubbedCalls, recordUnstubbedCalls } from './support/unstubbed';

const CONTROLS =
  'button, [role="button"], select, textarea, input:not([type="hidden"], [type="checkbox"], [type="radio"])';

const screenOf = (page: Page): Locator => page.getByRole('main').last();

/** Every size of text drawn on the screen, smallest first. Drawings such as barcodes are left out. */
const textSizes = (page: Page): Promise<{ size: number; text: string }[]> =>
  screenOf(page).evaluate((main) => {
    const found: { size: number; text: string }[] = [];
    for (const element of main.querySelectorAll('*')) {
      if (element.closest('svg, option')) continue;
      const own = [...element.childNodes].filter((node) => node.nodeType === Node.TEXT_NODE);
      const text = own.map((node) => node.textContent?.trim()).join('');
      if (!text || !element.checkVisibility()) continue;
      found.push({ size: Number.parseFloat(getComputedStyle(element).fontSize), text });
    }
    return found.sort((a, b) => a.size - b.size);
  });

/** What is wrong with the controls in `scope`: too small, narrower than its label, or covered in the middle. */
const faultyControls = (scope: Locator): Promise<string[]> =>
  scope.evaluate((root, selector) => {
    const faults: string[] = [];
    for (const element of root.querySelectorAll(selector)) {
      if (!element.checkVisibility()) continue;
      element.scrollIntoView({ block: 'center', inline: 'nearest' });
      const box = element.getBoundingClientRect();
      const name =
        element.getAttribute('aria-label') ||
        element.textContent?.trim().slice(0, 40) ||
        element.getAttribute('placeholder') ||
        element.outerHTML.slice(0, 80);
      if (Math.round(box.width) < 44 || Math.round(box.height) < 44) {
        faults.push(`${name}: ${box.width}x${box.height}`);
      }
      if (element.matches('button')) {
        const over = element.scrollWidth - element.clientWidth;
        if (over > 0) faults.push(`${name}: the label sticks out by ${over}px`);
      }
      const middle = box.x + box.width / 2;
      if (middle < 0 || middle > window.innerWidth) continue;
      const hit = document.elementFromPoint(middle, box.y + box.height / 2);
      if (!element.contains(hit)) faults.push(`${name}: covered by ${hit?.outerHTML.slice(0, 80)}`);
    }
    return faults;
  }, CONTROLS);

/** Entrance animations scale and slide, so this measures until they are done. */
async function expectControls(scope: Locator): Promise<void> {
  await expect(scope.locator(CONTROLS).filter({ visible: true }).first()).toBeVisible();
  await expect(async () => expect(await faultyControls(scope)).toEqual([])).toPass({
    timeout: 5000,
  });
}

interface Screen {
  path: string;
  shows: (erp: ErpWorkspace) => string;
}

// OPS-M10: buttons were 13 to 36px high, and fields 41px.
const controlScreens: Screen[] = [
  { path: '/brands', shows: (erp) => erp.brands[0].name ?? '' },
  { path: '/categories', shows: (erp) => erp.categories[0].name ?? '' },
  { path: '/warehouses', shows: (erp) => erp.warehouses[0].name ?? '' },
  { path: '/products', shows: () => 'CUP-12' },
  { path: '/transfers', shows: () => '#274' },
  { path: '/purchasing', shows: () => 'PO-2026-041' },
  { path: '/purchasing/17', shows: () => '$166.88' },
  { path: '/suppliers', shows: (erp) => erp.suppliers[0].name ?? '' },
];

// OPS-M13: list headers, chips, captions and SKUs were 10 and 11px.
const textScreens: (Screen & { sideways?: true })[] = [
  { path: '', shows: () => 'SYR-VAN-750' },
  { path: '/alerts', shows: () => 'CUP-12' },
  { path: '/stock-takes', shows: () => '136' },
  // These two still scroll sideways, for a reason this file does not cover.
  { path: '/suppliers', shows: (erp) => erp.suppliers[0].name ?? '', sideways: true },
  { path: `/products/${ERP_LONG_PRODUCT_ID}`, shows: () => 'BEAN-ETH', sideways: true },
];

async function open(page: Page, erp: ErpWorkspace, screen: Screen): Promise<void> {
  await page.goto(`${ERP_URL}${screen.path}`);
  await expect(screenOf(page)).toContainText(screen.shows(erp));
}

for (const language of MOBILE_LANGUAGES) {
  for (const width of [440, 390]) {
    test(`every control is large enough to tap in ${language} at ${width}px`, async ({
      page,
      context,
    }) => {
      await page.setViewportSize({ width, height: 956 });
      const unstubbed = await recordUnstubbedCalls(context);
      const erp = await stubErpWorkspace(page, context, { language, now: null });
      for (const screen of controlScreens) {
        await test.step(screen.path, async () => {
          await open(page, erp, screen);
          await expectControls(screenOf(page));
          // Leaving with a request open would read as a leak.
          await unstubbed.settled();
        });
      }
      await expectNoUnstubbedCalls(page, unstubbed);
    });

    test(`no text is under 12px in ${language} at ${width}px`, async ({ page, context }) => {
      await page.setViewportSize({ width, height: 956 });
      const erp = await stubErpWorkspace(page, context, { language, now: null });
      for (const screen of textScreens) {
        await test.step(screen.path || '/', async () => {
          await open(page, erp, screen);
          const sizes = await textSizes(page);
          expect(sizes.length).toBeGreaterThan(5);
          expect(sizes.filter(({ size }) => size < 12)).toEqual([]);
          if (!screen.sideways) await expectNoHorizontalOverflow(page);
        });
      }
    });
  }

  test(`the filters and a delete question have large controls in ${language}`, async ({
    page,
    context,
  }) => {
    await stubErpWorkspace(page, context, { language, now: null });
    await page.goto(`${ERP_URL}/products`);
    await screenOf(page).getByRole('button', { name: 'Filters', exact: true }).tap();
    const filters = page.getByRole('dialog');
    await expectControls(filters);
    await expectTapTarget(filters.getByRole('button', { name: 'Close filters', exact: true }));

    await page.goto(`${ERP_URL}/products/${ERP_LONG_PRODUCT_ID}`);
    await page.getByTestId('product-delete-button').tap();
    const question = page.getByRole('dialog');
    await expectControls(question);
    await expectFitsViewport(question);
    await page.keyboard.press('Escape');
    await expect(question).toHaveCount(0);
  });
}

/** How far the icon is from the middle of its button, and from the button's start edge. */
const iconPlace = (button: Locator): Promise<{ x: number; y: number; start: number }> =>
  button.evaluate((element) => {
    const icon = element.querySelector('svg');
    if (!icon) throw new Error('No icon in the button');
    const [box, mark] = [element.getBoundingClientRect(), icon.getBoundingClientRect()];
    const rtl = getComputedStyle(element).direction === 'rtl';
    return {
      x: Math.abs(mark.x + mark.width / 2 - box.x - box.width / 2),
      y: Math.abs(mark.y + mark.height / 2 - box.y - box.height / 2),
      start: Math.round(rtl ? box.right - mark.right : mark.x - box.x),
    };
  });

async function expectIconCentred(button: Locator): Promise<void> {
  await expect(async () => {
    const place = await iconPlace(button);
    expect(Math.max(place.x, place.y), `the icon in ${button} is in the middle`).toBeLessThan(1);
  }).toPass({ timeout: 5000 });
}

for (const language of MOBILE_LANGUAGES) {
  test(`a lone icon is in the middle of its button in ${language}`, async ({ page, context }) => {
    await stubErpWorkspace(page, context, { language, now: null });
    const main = screenOf(page);
    await page.goto(`${ERP_URL}/products`);
    const filters = main.getByRole('button', { name: 'Filters', exact: true });
    // An icon with a label beside it stays at the start: 12px of padding and the border.
    expect((await iconPlace(filters)).start).toBe(13);
    await filters.tap();
    await expectIconCentred(page.getByRole('button', { name: 'Close filters', exact: true }));

    await page.goto(`${ERP_URL}/products/${ERP_LONG_PRODUCT_ID}`);
    await page.getByTestId('product-delete-button').tap();
    await expectIconCentred(page.getByRole('button', { name: 'Close dialog', exact: true }));

    await page.goto(`${ERP_URL}/transfers`);
    await main.getByRole('button', { name: /New Transfer$/ }).tap();
    await expectIconCentred(page.getByRole('button', { name: 'Remove transfer item 1' }));

    await page.goto(`${ERP_URL}/purchasing`);
    await main.getByRole('button', { name: /New Order$|أمر جديد$/ }).tap();
    await expectIconCentred(page.getByRole('button', { name: /^(Remove item|إزالة العنصر)$/ }));
  });

  test(`product names in a stock take are whole in ${language}`, async ({ page, context }) => {
    await page.setViewportSize({ width: 390, height: 956 });
    const erp = await stubErpWorkspace(page, context, { language, now: null });
    await page.goto(`${ERP_URL}/stock-takes`);
    for (const id of ['6187', '6212']) {
      const name = erp.products.find((product) => product.id === id)?.name ?? '';
      const text = screenOf(page).getByText(name, { exact: true });
      await expect(text).toBeVisible();
      const cut = await text.evaluate((element) => element.scrollWidth - element.clientWidth);
      expect(cut, `${name} is cut by ${cut}px`).toBeLessThanOrEqual(0);
    }
  });

  test(`product labels stay inside their card in ${language}`, async ({ page, context }) => {
    const erp = await stubErpWorkspace(page, context, { language, now: null });
    for (const width of [440, 390]) {
      await page.setViewportSize({ width, height: 956 });
      await page.goto(`${ERP_URL}/products/${ERP_LONG_PRODUCT_ID}`);
      const label = screenOf(page).getByText(erp.brands[0].name ?? '', { exact: true });
      await expect(label).toBeVisible();
      const card = label.locator('xpath=ancestor::div[contains(@class, "rounded-xl")][1]');
      const [inner, outer] = [await label.boundingBox(), await card.boundingBox()];
      if (!inner || !outer) throw new Error('No box to measure');
      expect(inner.x).toBeGreaterThanOrEqual(outer.x);
      expect(inner.x + inner.width).toBeLessThanOrEqual(outer.x + outer.width);
    }
  });
}

for (const [path, name] of [
  ['/products', 'Cup lid 12 oz'],
  ['/purchasing', 'PO-2026-041'],
]) {
  test(`a link in ${path} is 44px high with its text in the middle`, async ({ page, context }) => {
    await stubErpWorkspace(page, context, { now: null });
    for (const width of [440, 1024]) {
      await page.setViewportSize({ width, height: 956 });
      await page.goto(`${ERP_URL}${path}`);
      const link = screenOf(page).getByRole('link').filter({ hasText: name });
      await expect(link).toBeVisible();
      const { height, offset } = await link.evaluate((element) => {
        const range = document.createRange();
        range.selectNodeContents(element);
        const [box, text] = [element.getBoundingClientRect(), range.getBoundingClientRect()];
        return { height: box.height, offset: box.y + box.height / 2 - text.y - text.height / 2 };
      });
      expect(Math.round(height)).toBeGreaterThanOrEqual(44);
      expect(Math.abs(offset)).toBeLessThanOrEqual(1);
    }
  });
}

test('small text comes back from 768px up', async ({ page, context }) => {
  await stubErpWorkspace(page, context, { now: null });
  await page.setViewportSize({ width: 767, height: 956 });
  await page.goto(`${ERP_URL}/alerts`);
  await expect(screenOf(page)).toContainText('CUP-12');
  const smallest = async (): Promise<number> => (await textSizes(page))[0].size;
  expect(await smallest()).toBe(12);

  await page.setViewportSize({ width: 768, height: 956 });
  expect(await smallest()).toBe(10);
  // Printed labels keep their size on narrow paper too.
  await page.setViewportSize({ width: 440, height: 956 });
  await page.emulateMedia({ media: 'print' });
  expect(await smallest()).toBe(10);
});
