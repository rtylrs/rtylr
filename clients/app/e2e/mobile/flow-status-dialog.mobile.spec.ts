import { test, expect } from '../fixtures';
import {
  captureMobile,
  expectFitsViewport,
  expectNoHorizontalOverflow,
  expectTapTarget,
} from './support/checks';
import { FLOW_PROJECT_ID, FLOW_URL, stubFlowWorkspace } from './support/flow';
import { MOBILE_LANGUAGES } from './support/session';

const labels = {
  en: {
    open: 'Statuses',
    name: 'Status name',
    newName: 'New status name',
    close: 'Close statuses',
    add: 'Add status',
  },
  ar: {
    open: 'الحالات',
    name: 'اسم الحالة',
    newName: 'اسم الحالة الجديدة',
    close: 'إغلاق الحالات',
    add: 'إضافة حالة',
  },
};

interface Box {
  x: number;
  y: number;
  width: number;
  height: number;
}

const overlap = (a: Box, b: Box): boolean =>
  a.x < b.x + b.width - 0.5 &&
  b.x < a.x + a.width - 0.5 &&
  a.y < b.y + b.height - 0.5 &&
  b.y < a.y + a.height - 0.5;

for (const language of MOBILE_LANGUAGES) {
  test(`The Statuses dialog shows whole names and separate colour targets (${language}) @screenshots`, async ({
    page,
    context,
  }) => {
    const flow = await stubFlowWorkspace(page, context, { language });
    const text = labels[language];
    await page.goto(`${FLOW_URL}/p/${FLOW_PROJECT_ID}`);
    await page.getByRole('button', { name: text.open, exact: true }).click();

    const dialog = page.locator('[role="dialog"][aria-modal="true"]');
    const panel = dialog.locator('> div').first();
    const names = dialog.getByRole('textbox', { name: text.name, exact: true });
    const statuses = flow.statuses.filter((status) => status.projectId === FLOW_PROJECT_ID);
    await expect(names).toHaveCount(statuses.length);
    await captureMobile(page, 'flow-status-dialog');

    for (const [index, status] of statuses.entries()) {
      const input = names.nth(index);
      await expect(input).toHaveValue(status.name ?? '');
      const measured = await input.evaluate((element) => ({
        width: element.getBoundingClientRect().width,
        scrollWidth: element.scrollWidth,
        clientWidth: element.clientWidth,
      }));
      expect
        .soft(measured.width, `"${status.name}" has room for a real name`)
        .toBeGreaterThanOrEqual(160);
      expect
        .soft(measured.scrollWidth, `"${status.name}" is shown whole`)
        .toBeLessThanOrEqual(measured.clientWidth);
      // A name typed in the other script still starts at its own first letter.
      await expect.soft(input).toHaveAttribute('dir', 'auto');
      // The alignment follows the page all the same, so the name stays beside its dot.
      await expect.soft(input).toHaveCSS('text-align', language === 'ar' ? 'right' : 'left');
    }
    await expect
      .soft(dialog.getByRole('textbox', { name: text.newName }))
      .toHaveAttribute('dir', 'auto');

    await expectFitsViewport(panel);
    await expectNoHorizontalOverflow(page, panel);
    await expectTapTarget(dialog.getByRole('button', { name: text.close, exact: true }));

    // Every swatch saves on the tap, so a finger must not be able to land on two.
    const swatches = dialog.locator('button[aria-pressed]');
    const drawn = await swatches.evaluateAll((buttons) =>
      buttons.map((button) => {
        const hit = button.getBoundingClientRect();
        const dot = (button.firstElementChild ?? button).getBoundingClientRect();
        return {
          hit: { x: hit.x, y: hit.y, width: hit.width, height: hit.height },
          dot: { width: dot.width, height: dot.height },
        };
      })
    );
    expect(drawn.length).toBeGreaterThan(statuses.length);
    const size = (box: { width: number; height: number }): string =>
      `${Math.round(box.width)}x${Math.round(box.height)}`;
    const small = drawn.filter(({ hit }) => hit.width < 43.5 || hit.height < 43.5);
    expect
      .soft([...new Set(small.map(({ hit }) => size(hit)))], 'every colour is a 44px target')
      .toEqual([]);
    const stretched = drawn.filter(({ dot }) => Math.abs(dot.width - dot.height) > 0.5);
    expect
      .soft([...new Set(stretched.map(({ dot }) => size(dot)))], 'every colour is drawn round')
      .toEqual([]);
    const collisions = drawn.filter(({ hit }, index) =>
      drawn.slice(index + 1).some((other) => overlap(hit, other.hit))
    );
    expect.soft(collisions.length, 'no two colour targets share a pixel').toBe(0);

    // The 13px radio is reached through its label.
    for (const label of await dialog.locator('label').all()) await expectTapTarget(label);

    await dialog.getByRole('button', { name: text.add }).scrollIntoViewIfNeeded();
    await expectNoHorizontalOverflow(page, panel);
    await captureMobile(page, 'flow-status-dialog-add');
  });
}
