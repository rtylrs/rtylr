import { test, expect, type Page } from '../fixtures';
import {
  expectFitsViewport,
  expectNoHorizontalOverflow,
  expectTapTarget,
  expectWithinWidth,
} from './support/checks';
import { PORTAL_URL, stubMobileSession } from './support/session';

/** Adds a bare box to the page, so each guard has something real to reject. */
async function inject(page: Page, parent: string, id: string, css: string): Promise<void> {
  await page.evaluate(
    ([parentSelector, boxId, style]) => {
      const box = document.createElement('div');
      box.id = boxId;
      box.style.cssText = style;
      document.querySelector(parentSelector)?.append(box);
    },
    [parent, id, css]
  );
  await expect(page.locator(`#${id}`)).toBeAttached();
}

test.describe('the phone guards reject what they should', () => {
  test.beforeEach(async ({ page, context }) => {
    await stubMobileSession(page, context);
    await page.goto(PORTAL_URL);
    await expect(page.locator('.portal-home-apps')).toBeVisible();
    await expectNoHorizontalOverflow(page);
  });

  test('a page wider than the phone', async ({ page }) => {
    await inject(page, '.portal-home', 'wide', 'width:700px;height:10px');
    await expect(expectNoHorizontalOverflow(page)).rejects.toThrow(
      /main#main-content[^\n]* is 7\d\dpx wide inside 383px[\s\S]*div#wide spans/
    );
  });

  test('a box outside the page that is wider than itself', async ({ page }) => {
    await inject(
      page,
      'body',
      'sheet',
      'position:fixed;inset:auto 0 0 0;height:100px;overflow:auto'
    );
    await inject(page, '#sheet', 'row', 'width:700px;height:10px');
    await expectNoHorizontalOverflow(page);
    await expect(expectNoHorizontalOverflow(page, page.locator('#sheet'))).rejects.toThrow(
      /div#sheet is 700px wide inside 440px[\s\S]*div#row spans/
    );
  });

  test('a control smaller than a fingertip', async ({ page }) => {
    await inject(page, '.portal-home', 'small', 'width:60px;height:30px');
    await inject(page, '.portal-home', 'big', 'width:44px;height:44px');
    await expectTapTarget(page.locator('#big'));
    await expect(expectTapTarget(page.locator('#small'))).rejects.toThrow(/at least 44x44px/);
    await expect(expectTapTarget(page.locator('#big'), 48)).rejects.toThrow(/at least 48x48px/);
  });

  test('page content that sticks out sideways, however far down it is', async ({ page }) => {
    await inject(page, '.portal-home', 'spacer', 'height:1400px');
    await inject(page, '.portal-home', 'reachable', 'width:200px;height:60px');
    await inject(page, '.portal-home', 'cut', 'margin-inline-start:300px;width:200px;height:60px');
    await expect(page.locator('#reachable')).not.toBeInViewport();
    await expectWithinWidth(page.locator('#reachable'));
    await expect(expectWithinWidth(page.locator('#cut'))).rejects.toThrow(/to sit inside 440px/);
  });

  test('a panel that hangs off the screen', async ({ page }) => {
    const panel = 'position:fixed;top:100px;width:200px;height:100px;';
    await inject(page, 'body', 'inside', `${panel}left:240px`);
    await inject(page, 'body', 'outside', `${panel}left:300px`);
    await inject(page, 'body', 'below', 'position:fixed;left:0;top:900px;width:100px;height:100px');
    await expectFitsViewport(page.locator('#inside'));
    await expect(expectFitsViewport(page.locator('#outside'))).rejects.toThrow(/to fit 440x956/);
    await expect(expectFitsViewport(page.locator('#below'))).rejects.toThrow(/to fit 440x956/);
  });
});

// Tailwind compiles `group-hover:` under `(hover: hover)` and Flow sizes its
// controls under `(pointer: coarse)`, so the phone project has to be a touch device.
test('the phone project has a coarse pointer that cannot hover', async ({ page, context }) => {
  await stubMobileSession(page, context);
  await page.goto(PORTAL_URL);
  const media = await page.evaluate(() => ({
    coarse: matchMedia('(pointer: coarse)').matches,
    noHover: matchMedia('(hover: none)').matches,
    fine: matchMedia('(pointer: fine)').matches,
    hover: matchMedia('(hover: hover)').matches,
  }));
  expect(media).toEqual({ coarse: true, noHover: true, fine: false, hover: false });
});
