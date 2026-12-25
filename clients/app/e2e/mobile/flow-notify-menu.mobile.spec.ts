import arFlow from '../../src/modules/flow/locales/ar/flow.json' with { type: 'json' };
import enFlow from '../../src/modules/flow/locales/en/flow.json' with { type: 'json' };
import { test, expect } from '../fixtures';
import { captureMobile, expectFitsViewport, expectTapTarget } from './support/checks';
import { FLOW_PROJECT_ID, FLOW_URL, stubFlowWorkspace } from './support/flow';
import { MOBILE_LANGUAGES } from './support/session';

const copy = { en: enFlow.notifyLevel, ar: arFlow.notifyLevel };

const views = [
  { name: 'board', path: '' },
  { name: 'list', path: '/list' },
];

for (const language of MOBILE_LANGUAGES) {
  for (const view of views) {
    test(`The project notifications menu fits the phone on the ${view.name} (${language}) @screenshots`, async ({
      page,
      context,
    }) => {
      const text = copy[language];
      const flow = await stubFlowWorkspace(page, context, { language });
      const saved: unknown[] = [];
      await page.route('**/hub/notification/v1/levels', (route) => {
        if (route.request().method() !== 'PUT') return route.fallback();
        saved.push(route.request().postDataJSON());
        return route.fulfill({ json: {} });
      });
      await page.goto(`${FLOW_URL}/p/${FLOW_PROJECT_ID}${view.path}`);
      await expect(page.getByRole('heading', { name: flow.projects[0].name })).toBeVisible();

      const bell = page.getByRole('button', {
        name: text.button.replace('{{level}}', text.default.title),
      });
      await bell.tap();

      const menu = page.getByRole('menu', { name: text.menu });
      await expectFitsViewport(menu);
      await menu.evaluate((element) =>
        Promise.all(element.getAnimations().map((animation) => animation.finished))
      );
      await captureMobile(page, `flow-notify-menu-${view.name}`);

      // Nothing may cover an option: probe its centre and both ends of its row.
      const options = menu.getByRole('menuitemradio');
      await expect(options).toHaveCount(4);
      const covered = await options.evaluateAll((elements) =>
        elements.flatMap((element) => {
          const box = element.getBoundingClientRect();
          const y = box.top + box.height / 2;
          return [box.left + 4, box.left + box.width / 2, box.right - 4]
            .filter((x) => !element.contains(document.elementFromPoint(x, y)))
            .map((x) => `${element.textContent} at ${Math.round(x)},${Math.round(y)}`);
        })
      );
      expect(covered, 'Something is drawn over these options').toEqual([]);
      await expect(menu.getByRole('menuitemradio', { checked: true })).toBeFocused();

      await page.keyboard.press('Escape');
      await expect(menu).toBeHidden();
      await expect(bell).toBeFocused();
      await expectTapTarget(bell);

      await bell.tap();
      await menu.getByRole('menuitemradio', { name: text.mute.title }).tap();
      await expect(menu).toBeHidden();
      await expect
        .poll(() => saved)
        .toEqual([
          { app: 'flow', scope_type: 'project', scope_id: FLOW_PROJECT_ID, level: 'mute' },
        ]);
    });
  }
}
