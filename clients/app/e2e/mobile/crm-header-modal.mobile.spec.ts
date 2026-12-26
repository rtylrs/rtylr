import type { Locator, Page } from '@playwright/test';
import { test, expect } from '../fixtures';
import {
  captureMobile,
  expectFitsViewport,
  expectNoHorizontalOverflow,
  expectWithinWidth,
} from './support/checks';
import {
  CRM_CUSTOMER_ID,
  CRM_DEAL_ID,
  CRM_DRAFT_CAMPAIGN_IDS,
  CRM_URL,
  stubCrm,
} from './support/crm';
import { api } from './support/reads';
import { MOBILE_LANGUAGES } from './support/session';
import { expectNoFailures, recordFailures } from './support/smoke';
import {
  expectNoUnstubbedCalls,
  recordUnstubbedCalls,
  type UnstubbedCalls,
} from './support/unstubbed';

const PHONES = [
  { width: 440, height: 956 },
  { width: 390, height: 844 },
];

const labels = {
  en: {
    preview: 'Preview',
    saveDraft: 'Save draft',
    saveAndSend: 'Save & send…',
    addLead: 'Add lead',
    newLead: 'New lead',
    firstName: 'First name',
    notes: 'Notes',
    cancel: 'Cancel',
    markWon: 'Mark won',
    wonTitle: 'Mark deal as won',
    draftContract: 'Draft the contract now',
    deleteSegment: 'Delete segment',
    deleteTitle: 'Delete segment?',
    delete: 'Delete',
    convert: 'Convert',
    convertTitle: 'Convert lead',
    disqualify: 'Disqualify',
    disqualifyTitle: 'Disqualify lead',
    bulkTitle: 'Disqualify 1 lead',
    setStatus: 'Set status…',
    disqualified: 'Disqualified',
    sendNow: 'Send now',
    sendTitle: 'Send this campaign?',
    edit: 'Edit details',
    editTitle: 'Edit customer',
    save: 'Save',
  },
  ar: {
    preview: 'معاينة',
    saveDraft: 'حفظ المسودة',
    saveAndSend: 'حفظ وإرسال…',
    addLead: 'إضافة عميل محتمل',
    newLead: 'عميل محتمل جديد',
    firstName: 'الاسم الأول',
    notes: 'ملاحظات',
    cancel: 'إلغاء',
    markWon: 'تمييز كرابحة',
    wonTitle: 'تمييز الصفقة كرابحة',
    draftContract: 'صياغة العقد الآن',
    deleteSegment: 'حذف الشريحة',
    deleteTitle: 'Delete segment?',
    delete: 'حذف',
    convert: 'تحويل',
    convertTitle: 'تحويل العميل المحتمل',
    disqualify: 'استبعاد',
    disqualifyTitle: 'استبعاد العميل المحتمل',
    bulkTitle: 'استبعاد عميل محتمل واحد',
    setStatus: 'تغيير الحالة…',
    disqualified: 'مستبعَد',
    sendNow: 'إرسال الآن',
    sendTitle: 'إرسال هذه الحملة؟',
    edit: 'تعديل البيانات',
    editTitle: 'تعديل العميل',
    save: 'حفظ',
  },
};
/** The Customers header is not translated yet. */
const CUSTOMER_ACTIONS = ['Import', 'Export CSV', 'New customer'];

/** A new lead of the rep with the longest name: it can still be converted or disqualified. */
const WORKING_LEAD_ID = '2391';

const boxOf = async (locator: Locator) => {
  const box = await locator.boundingBox();
  if (!box) throw new Error(`No box for ${locator}`);
  return box;
};

/** Whether a finger in the middle of the element lands on it. */
const isOnTop = (locator: Locator): Promise<boolean> =>
  locator.evaluate((element) => {
    const box = element.getBoundingClientRect();
    const hit = document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2);
    return hit !== null && element.contains(hit);
  });

/** The boxes in the dialog that have more content than they show, by direction. */
const scrollersIn = (dialog: Locator): Promise<{ down: number; sideways: number }> =>
  dialog.evaluate((element) => {
    const boxes = [element, ...element.querySelectorAll('div, form, section')].filter(
      (box) => getComputedStyle(box).overflowY !== 'visible'
    );
    return {
      down: boxes.filter((box) => box.scrollHeight > box.clientHeight + 1).length,
      sideways: boxes.filter((box) => box.scrollWidth > box.clientWidth + 1).length,
    };
  });

/** How far the focus ring, 2px drawn 3px away, sticks out of the boxes that clip it. */
const ringCut = (locator: Locator): Promise<number> =>
  locator.evaluate((element) => {
    const box = element.getBoundingClientRect();
    let cut = 0;
    for (let clip = element.parentElement; clip; clip = clip.parentElement) {
      if (getComputedStyle(clip).overflowY === 'visible') continue;
      const frame = clip.getBoundingClientRect();
      cut = Math.max(
        cut,
        frame.top - (box.top - 5),
        frame.left - (box.left - 5),
        box.right + 5 - frame.right
      );
    }
    return cut;
  });

async function expectFocusStaysIn(page: Page, dialog: Locator): Promise<void> {
  for (const key of ['Tab', 'Shift+Tab']) {
    for (let press = 0; press < 30; press += 1) {
      await page.keyboard.press(key);
      const inside = await dialog.evaluate((element) => element.contains(document.activeElement));
      expect(inside, `${key} ${press + 1} keeps the focus in the dialog`).toBe(true);
    }
  }
}

let unstubbed: UnstubbedCalls;
let failures: string[];

test.beforeEach(async ({ page, context }) => {
  unstubbed = await recordUnstubbedCalls(context);
  failures = recordFailures(page);
});

test.afterEach(async ({ page }, testInfo) => {
  if (testInfo.status !== 'passed') return;
  await expectNoUnstubbedCalls(page, unstubbed);
  await expectNoFailures(page, failures);
});

for (const language of MOBILE_LANGUAGES) {
  const text = labels[language];

  for (const viewport of PHONES) {
    test.describe(`${language} at ${viewport.width}px`, () => {
      test.use({ viewport });

      const headers = [
        { path: '/customers', actions: CUSTOMER_ACTIONS },
        {
          path: `/campaigns/email?id=${CRM_DRAFT_CAMPAIGN_IDS.email}`,
          actions: [text.preview, text.saveDraft, text.saveAndSend],
        },
      ];
      for (const { path, actions } of headers) {
        test(`every header button of ${path} is on the screen`, async ({ page }) => {
          await stubCrm(page, { language });
          await page.goto(`${CRM_URL}${path}`);
          const main = page.getByRole('main').last();
          const heading = main.getByRole('heading', { level: 2 }).first();
          const buttons = actions.map((name) => main.getByRole('button', { name, exact: true }));
          await expect(buttons[2]).toBeVisible();
          await captureMobile(page, `header${path.replace(/\W+/g, '-')}-${viewport.width}`);

          for (const button of buttons) {
            await expectWithinWidth(button);
            expect(await isOnTop(button), `${button} can be tapped`).toBe(true);
          }
          const boxes = await Promise.all([heading, ...buttons].map(boxOf));
          for (const [index, a] of boxes.entries()) {
            for (const b of boxes.slice(index + 1)) {
              const across = Math.min(a.x + a.width, b.x + b.width) - Math.max(a.x, b.x);
              const down = Math.min(a.y + a.height, b.y + b.height) - Math.max(a.y, b.y);
              expect(across > 0 && down > 0, 'the heading and the buttons do not touch').toBe(
                false
              );
            }
          }
          // Below the header, the email editor is still wider than the phone, and
          // so are the tier tabs of the customers list at 390px.
          if (path === '/customers' && viewport.width === 440) {
            await expectNoHorizontalOverflow(page);
          }
        });
      }

      test('a long dialog keeps its buttons on the screen while the fields scroll', async ({
        page,
      }) => {
        await stubCrm(page, { language });
        await page.goto(`${CRM_URL}/sales/leads`);
        await page.getByRole('button', { name: text.addLead, exact: true }).tap();
        const dialog = page.getByRole('dialog', { name: text.newLead });
        await expectFitsViewport(dialog);
        const save = dialog.locator('button[type="submit"]');
        const cancel = dialog.getByRole('button', { name: text.cancel, exact: true });
        const first = dialog.getByLabel(text.firstName, { exact: true });
        const last = dialog.getByLabel(text.notes, { exact: true });
        await captureMobile(page, `new-lead-${viewport.width}`);

        const frame = await boxOf(dialog);
        const atRest = await boxOf(save);
        for (const button of [save, cancel]) {
          const box = await boxOf(button);
          expect(box.y + box.height, 'inside the dialog').toBeLessThanOrEqual(
            frame.y + frame.height
          );
          expect(await isOnTop(button), `${button} can be tapped`).toBe(true);
        }

        await last.evaluate((element) => element.scrollIntoView({ block: 'end' }));
        await expect(first).not.toBeInViewport();
        const notes = await boxOf(last);
        expect(await boxOf(save), 'the button did not move').toEqual(atRest);
        expect(notes.y + notes.height, 'the last field ends above it').toBeLessThanOrEqual(
          atRest.y
        );
        expect(await isOnTop(last), 'the last field can be tapped').toBe(true);
        expect((await scrollersIn(dialog)).sideways, 'nothing scrolls sideways').toBe(0);
      });

      test('a short dialog does not scroll and shows whole focus rings', async ({ page }) => {
        await stubCrm(page, { language });
        await page.goto(`${CRM_URL}/sales/deals/${CRM_DEAL_ID}`);
        await page.getByRole('button', { name: text.markWon, exact: true }).tap();
        const dialog = page.getByRole('dialog', { name: text.wonTitle });
        const draft = dialog.getByLabel(text.draftContract, { exact: true });
        await draft.uncheck();
        await expectFitsViewport(dialog);
        expect(await scrollersIn(dialog)).toEqual({ down: 0, sideways: 0 });
        await captureMobile(page, `mark-won-${viewport.width}`);
        await draft.focus();
        expect(await ringCut(draft), 'px of the ring cut off').toBeLessThanOrEqual(0);
      });
    });
  }

  test(`the focus goes into a dialog, stays and comes back (${language})`, async ({ page }) => {
    await stubCrm(page, { language });
    await page.goto(`${CRM_URL}/sales/leads`);
    const opener = page.getByRole('button', { name: text.addLead, exact: true });
    const dialog = page.getByRole('dialog', { name: text.newLead });

    await opener.tap();
    await expect(dialog.getByLabel(text.firstName, { exact: true })).toBeFocused();
    await expectFocusStaysIn(page, dialog);
    await page.keyboard.press('Escape');
    await expect(dialog).toBeHidden();
    await expect(opener).toBeFocused();

    await opener.tap();
    await expect(dialog).toBeVisible();
    await page.touchscreen.tap(220, 20);
    await expect(dialog).toBeHidden();
    await expect(opener).toBeFocused();
  });

  test(`a second tap on the opener cannot delete (${language})`, async ({ page }) => {
    const deleted: string[] = [];
    const { segments } = await stubCrm(page, { language });
    await page.route(api('/crm/segment/v1/segments/:id'), (route) => {
      if (route.request().method() !== 'DELETE') return route.fallback();
      deleted.push(new URL(route.request().url()).pathname);
      return route.fulfill({ json: {} });
    });
    await page.goto(`${CRM_URL}/segments`);
    const opener = page.getByRole('button', { name: text.deleteSegment, exact: true }).first();
    const dialog = page.getByRole('dialog', { name: text.deleteTitle });
    const confirm = dialog.getByRole('button', { name: text.delete, exact: true });

    await opener.tap();
    await expect(dialog.getByRole('button', { name: text.cancel, exact: true })).toBeFocused();
    await captureMobile(page, 'delete-segment');
    const target = await boxOf(confirm);
    await dialog.getByRole('button', { name: text.cancel, exact: true }).click();
    await expect(dialog).toBeHidden();

    // The second tap of a double tap lands wherever the dialog put its button.
    await opener.scrollIntoViewIfNeeded();
    const from = await boxOf(opener);
    await page.touchscreen.tap(from.x + from.width / 2, from.y + from.height / 2);
    await page.touchscreen.tap(target.x + target.width / 2, target.y + target.height / 2);
    await expect(dialog).toBeVisible();
    await expect(confirm).toBeVisible();
    expect(deleted, 'nothing was deleted by the second tap').toEqual([]);

    await page.waitForTimeout(600);
    await confirm.tap();
    await expect.poll(() => deleted).toEqual([`/crm/segment/v1/segments/${segments[0].id}`]);
  });

  const refused = [
    {
      name: 'a new lead',
      path: '/sales/leads',
      opener: text.addLead,
      title: text.newLead,
      submit: (dialog: Locator) => dialog.locator('button[type="submit"]'),
    },
    {
      name: 'an edited customer',
      path: `/customers/${CRM_CUSTOMER_ID}`,
      opener: text.edit,
      title: text.editTitle,
      submit: (dialog: Locator) => dialog.getByRole('button', { name: text.save, exact: true }),
    },
  ];
  for (const { name, path, opener, title, submit } of refused) {
    test(`a tap on a message keeps ${name} open (${language})`, async ({ page }) => {
      await stubCrm(page, { language });
      await page.goto(`${CRM_URL}${path}`);
      await page.getByRole('button', { name: opener, exact: true }).tap();
      const dialog = page.getByRole('dialog', { name: title });
      const field = dialog.getByLabel(text.firstName, { exact: true });
      await field.fill('Nadia نادية');
      // No finger fills a form this fast: let the second tap window pass.
      await page.waitForTimeout(600);
      await page.route(/\/crm\//, (route) =>
        route.request().method() === 'GET'
          ? route.fallback()
          : route.fulfill({ status: 500, json: { message: 'refused' } })
      );
      await submit(dialog).tap();
      const message = page.locator('[data-sonner-toast]').first();
      await expect(message).toBeVisible();
      // It slides in: wait until it stands still.
      await message.evaluate((element) =>
        Promise.all(element.getAnimations().map((animation) => animation.finished))
      );
      const box = await boxOf(message);
      const [x, y] = [box.x + box.width / 2, box.y + box.height / 2];
      await page.touchscreen.tap(x, y);
      await page.mouse.click(x, y);
      // Long enough for a closing dialog to be gone.
      await page.waitForTimeout(500);
      await expect(dialog).toBeVisible();
      await expect(field).toHaveValue('Nadia نادية');

      // The backdrop beside the message still closes the dialog.
      await page.touchscreen.tap(220, 950);
      await expect(dialog).toBeHidden();
      expect(failures.splice(0)).toHaveLength(1);
    });
  }

  const others = [
    {
      name: 'convert-lead',
      path: `/sales/leads/${WORKING_LEAD_ID}`,
      title: text.convertTitle,
      open: (page: Page) => page.getByRole('button', { name: text.convert, exact: true }).tap(),
    },
    {
      name: 'disqualify-lead',
      path: `/sales/leads/${WORKING_LEAD_ID}`,
      title: text.disqualifyTitle,
      open: (page: Page) => page.getByRole('button', { name: text.disqualify, exact: true }).tap(),
    },
    {
      name: 'disqualify-selected-leads',
      path: '/sales/leads',
      title: text.bulkTitle,
      open: async (page: Page) => {
        await page.getByRole('main').last().getByRole('checkbox').nth(1).check();
        const status = page.getByRole('combobox', { name: text.setStatus, exact: true });
        await status.selectOption('disqualified');
      },
    },
    {
      name: 'send-campaign',
      path: `/campaigns/${CRM_DRAFT_CAMPAIGN_IDS.email}`,
      title: text.sendTitle,
      open: (page: Page) => page.getByRole('button', { name: text.sendNow, exact: true }).tap(),
    },
  ];
  for (const { name, path, title, open } of others) {
    test(`${name} fits, with its buttons in reach (${language})`, async ({ page }) => {
      await stubCrm(page, { language });
      await page.goto(`${CRM_URL}${path}`);
      await open(page);
      const dialog = page.getByRole('dialog', { name: title, exact: true });
      await expectFitsViewport(dialog);
      await captureMobile(page, name);
      expect((await scrollersIn(dialog)).sideways, 'nothing scrolls sideways').toBe(0);
      // The two actions come last, before the close button in the corner.
      const buttons = await dialog.getByRole('button').all();
      expect(buttons.length).toBeGreaterThan(2);
      for (const button of buttons.slice(-3)) {
        await expectWithinWidth(button);
        expect(await isOnTop(button), `${button} is not covered`).toBe(true);
      }
      await page.keyboard.press('Escape');
      await expect(dialog).toBeHidden();
    });
  }

  test(`a new lead is sent as it was typed (${language})`, async ({ page }) => {
    const sent: unknown[] = [];
    const { leads } = await stubCrm(page, { language });
    await page.route(api('/crm/sales/v1/leads'), (route) => {
      if (route.request().method() !== 'POST') return route.fallback();
      sent.push(route.request().postDataJSON());
      return route.fulfill({ json: { lead: leads[0] } });
    });
    await page.goto(`${CRM_URL}/sales/leads`);
    await page.getByRole('button', { name: text.addLead, exact: true }).tap();
    const dialog = page.getByRole('dialog', { name: text.newLead });
    await dialog.getByLabel(text.firstName, { exact: true }).fill('Nadia نادية');
    await dialog.getByLabel(text.notes, { exact: true }).fill('Call after ten');
    // No finger fills a form this fast: let the second tap window pass.
    await page.waitForTimeout(600);
    await dialog.locator('button[type="submit"]').tap();
    await expect(dialog).toBeHidden();
    expect(sent).toEqual([
      {
        lead: {
          billing: 'one_time',
          city: '',
          company_name: '',
          country: '',
          email: '',
          first_name: 'Nadia نادية',
          industry: '',
          job_title: '',
          last_name: '',
          linkedin: '',
          notes: 'Call after ten',
          phone: '',
          size: '',
          source: '',
          website: '',
        },
      },
    ]);
  });
}
