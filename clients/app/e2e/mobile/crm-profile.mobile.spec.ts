import type { Locator } from '@playwright/test';
import { test, expect } from '../fixtures';
import { charBox } from './support/bidi';
import {
  captureMobile,
  expectFitsViewport,
  expectNoHorizontalOverflow,
  expectWithinWidth,
} from './support/checks';
import { CRM_CUSTOMER_ID, CRM_URL, crmCustomers, fullName, stubCrm } from './support/crm';
import { api } from './support/reads';
import { MOBILE_LANGUAGES, type MobileLanguage } from './support/session';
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
    edit: 'Edit details',
    exportGdpr: 'Export GDPR',
    merge: 'Merge',
    delete: 'Delete',
    stats: ['Total spent', 'Visits', 'Loyalty points', 'Last visit'],
    lastVisit: 'Mar 10, 2026',
    side: ['Tier progress', 'Adjust points', 'Notes'],
    title: 'Edit customer',
    firstName: 'First name',
    lastName: 'Last name',
    phone: 'Phone',
    save: 'Save',
  },
  ar: {
    edit: 'تعديل البيانات',
    exportGdpr: 'تصدير البيانات (GDPR)',
    merge: 'دمج',
    delete: 'حذف',
    stats: ['إجمالي الإنفاق', 'الزيارات', 'نقاط الولاء', 'آخر زيارة'],
    lastVisit: '10 مارس 2026',
    side: ['التقدّم نحو المستوى التالي', 'تعديل النقاط', 'ملاحظات'],
    title: 'تعديل العميل',
    firstName: 'الاسم الأول',
    lastName: 'اسم العائلة',
    phone: 'الهاتف',
    save: 'حفظ',
  },
};

const boxOf = async (locator: Locator) => {
  const box = await locator.boundingBox();
  if (!box) throw new Error(`No box for ${locator}`);
  return box;
};

const isOnTop = (locator: Locator): Promise<boolean> =>
  locator.evaluate((element) => {
    const box = element.getBoundingClientRect();
    const hit = document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2);
    return hit !== null && element.contains(hit);
  });

/** The profile of the customer with the long name, under another name. */
const customersNamed = (language: MobileLanguage, firstName: string, lastName: string) =>
  crmCustomers(language).map((row) =>
    row.id === CRM_CUSTOMER_ID ? { ...row, firstName, lastName } : row
  );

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

      test('the whole profile is on the screen', async ({ page }) => {
        await stubCrm(page, { language });
        await page.goto(`${CRM_URL}/customers/${CRM_CUSTOMER_ID}`);
        const main = page.getByRole('main').last();
        const buttons = [text.edit, text.exportGdpr, text.merge, text.delete].map((name) =>
          main.getByRole('button', { name, exact: true })
        );
        await expect(buttons[0]).toBeVisible();
        await captureMobile(page, `profile-${viewport.width}`);

        await expectNoHorizontalOverflow(page);
        const parts = [
          ...text.stats.map((label) => main.getByText(label, { exact: true })),
          ...text.side.map((name) => main.getByRole('heading', { name, exact: true })),
        ];
        for (const part of [...buttons, ...parts]) {
          await expectWithinWidth(part);
          expect(await isOnTop(part), `${part} is not covered`).toBe(true);
        }

        // The figures are read two by two, and the date is a date.
        const [spent, visits, points, last] = await Promise.all(
          text.stats.map((label) => boxOf(main.getByText(label, { exact: true })))
        );
        expect(spent.y).toBe(visits.y);
        expect(points.y).toBe(last.y);
        expect(points.y).toBeGreaterThan(spent.y + spent.height);
        const figure = main.getByText(text.stats[3], { exact: true }).locator('xpath=..');
        await expect(figure).toHaveText(`${text.stats[3]}${text.lastVisit}`);
        await main.getByRole('heading', { name: text.side[0] }).scrollIntoViewIfNeeded();
        await captureMobile(page, `profile-side-${viewport.width}`);
      });

      test('both names fit in the edit dialog', async ({ page }) => {
        await stubCrm(page, { language });
        await page.goto(`${CRM_URL}/customers/${CRM_CUSTOMER_ID}`);
        await page.getByRole('button', { name: text.edit, exact: true }).tap();
        const dialog = page.getByRole('dialog', { name: text.title });
        await expectFitsViewport(dialog);
        await captureMobile(page, `edit-customer-${viewport.width}`);
        const frame = await boxOf(dialog);
        for (const label of [text.firstName, text.lastName, text.phone]) {
          const field = dialog.getByLabel(label, { exact: true });
          const box = await boxOf(field);
          expect(box.x, `${label} starts in the dialog`).toBeGreaterThan(frame.x);
          expect(box.x + box.width, `${label} ends in the dialog`).toBeLessThan(
            frame.x + frame.width
          );
          expect(await isOnTop(field), `${label} can be tapped`).toBe(true);
        }
        const wide = await dialog.evaluate((element) =>
          [element, ...element.querySelectorAll('div, form')].some(
            (box) =>
              getComputedStyle(box).overflowY !== 'visible' && box.scrollWidth > box.clientWidth + 1
          )
        );
        expect(wide, 'the dialog scrolls sideways').toBe(false);
      });
    });
  }

  const names = [
    {
      kind: 'long Arabic',
      first: 'عبد الرحمن نور الدين',
      last: 'الشهابي المقدسي الطرابلسي (المعادي)',
    },
    {
      kind: 'long Latin',
      first: 'Alexandra-Victoria',
      last: 'Konstantinopoulou Al-Mashhadani (VIP)',
    },
    { kind: 'mixed', first: 'Nadia نادية', last: 'صعب (Saab)' },
  ];
  for (const { kind, first, last } of names) {
    test(`a ${kind} name, the phone and the email read in their own order (${language})`, async ({
      page,
    }) => {
      const customers = customersNamed(language, first, last);
      await stubCrm(page, { language, customers });
      await page.goto(`${CRM_URL}/customers/${CRM_CUSTOMER_ID}`);
      const main = page.getByRole('main').last();
      const customer = customers.find((row) => row.id === CRM_CUSTOMER_ID);
      const name = main.getByRole('heading', { name: fullName(customer), exact: true });
      await expectWithinWidth(name);
      await captureMobile(page, `profile-name-${kind.replace(' ', '-')}`);

      // The name reads from its own first letter, whatever the page's direction.
      const title = name.getByText(fullName(customer), { exact: true });
      const opening = await charBox(title, 0);
      const closing = await charBox(title, -1);
      const [firstBox, secondBox] = [opening, await charBox(title, 1)];
      const latin = /^[A-Z]/.test(first);
      expect(firstBox.left < secondBox.left, 'the first letters follow their script').toBe(latin);
      // The closing bracket ends the name: on the far side of the letter before it.
      const beforeClosing = await charBox(title, -2);
      expect(closing.left > beforeClosing.left, 'the bracket closes the name').toBe(latin);

      for (const value of [customer?.phone ?? '', customer?.email ?? '']) {
        const shown = main.getByText(value, { exact: true });
        await expectWithinWidth(shown);
        const [start, end] = [await charBox(shown, 0), await charBox(shown, 5)];
        expect(end.left, `${value} runs left to right`).toBeGreaterThan(start.left);
      }
    });
  }

  test(`an edit is sent as it was typed, and the focus stays in the dialog (${language})`, async ({
    page,
  }) => {
    const sent: unknown[] = [];
    const { customers } = await stubCrm(page, { language });
    await page.route(api('/crm/customer/v1/customers/:id'), (route) => {
      if (route.request().method() === 'GET') return route.fallback();
      sent.push([route.request().method(), route.request().postDataJSON()]);
      return route.fulfill({ json: { customer: customers[0] } });
    });
    await page.goto(`${CRM_URL}/customers/${CRM_CUSTOMER_ID}`);
    await page.getByRole('button', { name: text.edit, exact: true }).click();
    const dialog = page.getByRole('dialog', { name: text.title });
    await expect(dialog.getByLabel(text.firstName, { exact: true })).toBeFocused();
    for (let press = 0; press < 20; press += 1) {
      await page.keyboard.press('Tab');
      expect(await dialog.evaluate((element) => element.contains(document.activeElement))).toBe(
        true
      );
    }
    await dialog.getByLabel(text.firstName, { exact: true }).fill('Nadia نادية');
    await dialog.getByLabel(text.phone, { exact: true }).fill('+961 00 000 199');
    await dialog.getByRole('button', { name: text.save, exact: true }).click();
    await expect(dialog).toBeHidden();
    const rest = {
      en: {
        address: 'Port Road, Building 14, Karantina',
        city: 'Beirut',
        country: 'Lebanon',
        last_name: 'Konstantinopoulou Al-Mashhadani',
        notes: 'Prefers a call before noon.',
        tags: ['Regular', 'Oat milk', 'Corporate orders'],
      },
      ar: {
        address: 'طريق المرفأ، مبنى 14، الكرنتينا',
        city: 'بيروت',
        country: 'لبنان',
        last_name: 'الشهابي المقدسي الطرابلسي',
        notes: 'يفضّل الاتصال قبل الظهر.',
        tags: ['زبون دائم', 'حليب الشوفان', 'طلبات الشركات'],
      },
    }[language];
    expect(sent).toEqual([
      [
        'PUT',
        {
          ...rest,
          consent: { email: false, marketing: true, sms: false },
          date_of_birth: '1988-06-02',
          email: 'alexandra.victoria.konstantinopoulou@customers.example',
          first_name: 'Nadia نادية',
          gender: 'female',
          is_active: true,
          phone: '+961 00 000 199',
        },
      ],
    ]);
  });
}
