import { test, expect } from '../fixtures';
import {
  CRM_CAMPAIGN_ID,
  CRM_CUSTOMER_ID,
  CRM_DEAL_ID,
  CRM_DRAFT_CAMPAIGN_IDS,
  CRM_LEAD_ID,
  CRM_SEGMENT_ID,
  CRM_URL,
  fullName,
  stubCrm,
  type CrmWorkspace,
} from './support/crm';
import { MOBILE_LANGUAGES, type MobileLanguage } from './support/session';
import {
  expectNoFailures,
  expectSmokeScreen,
  recordFailures,
  type SmokeScreen,
} from './support/smoke';
import { expectNoUnstubbedCalls, recordUnstubbedCalls } from './support/unstubbed';

interface Screen extends Omit<SmokeScreen<CrmWorkspace>, 'heading'> {
  heading: Record<MobileLanguage, string> | ((crm: CrmWorkspace) => string);
  /** A stubbed value the screen puts in one of its text fields. */
  filled?: (crm: CrmWorkspace) => string | undefined;
}

const byId = <T extends { id?: string }>(rows: T[], id: string): T => {
  const row = rows.find((candidate) => candidate.id === id);
  if (!row) throw new Error(`No row ${id} in the stubbed data`);
  return row;
};

const screens: Screen[] = [
  {
    path: '',
    heading: { en: 'Dashboard', ar: 'لوحة المعلومات' },
    // The first task in the list is about this deal.
    shows: (crm) => byId(crm.deals, '7341').title,
  },
  {
    path: '/customers',
    heading: { en: 'Customers', ar: 'العملاء' },
    shows: (crm) => fullName(crm.customers[0]),
  },
  { path: '/customers/new', heading: { en: 'New customer', ar: 'عميل جديد' } },
  { path: '/customers/import', heading: { en: 'Import customers', ar: 'استيراد العملاء' } },
  {
    path: `/customers/merge?primary=${CRM_CUSTOMER_ID}`,
    heading: { en: 'Merge customers', ar: 'دمج العملاء' },
    shows: (crm) => fullName(byId(crm.customers, CRM_CUSTOMER_ID)),
  },
  {
    path: `/customers/${CRM_CUSTOMER_ID}`,
    heading: (crm) => fullName(byId(crm.customers, CRM_CUSTOMER_ID)),
    shows: (crm) => byId(crm.customers, CRM_CUSTOMER_ID).phone,
  },
  {
    path: '/loyalty',
    heading: { en: 'Loyalty program', ar: 'برنامج الولاء' },
    shows: (crm) => crm.tiers[1].name,
  },
  {
    path: '/loyalty/members',
    heading: { en: 'Loyalty members', ar: 'أعضاء الولاء' },
    shows: (crm) => fullName(byId(crm.customers, CRM_CUSTOMER_ID)),
  },
  {
    path: '/loyalty/rewards',
    heading: { en: 'Rewards catalog', ar: 'كتالوج المكافآت' },
    shows: (crm) => crm.rewards[1].name,
  },
  {
    path: '/loyalty/tiers',
    heading: { en: 'Loyalty tiers', ar: 'مستويات الولاء' },
    shows: (crm) => crm.tiers[2].name,
  },
  {
    path: '/campaigns',
    heading: { en: 'Campaigns', ar: 'الحملات' },
    shows: (crm) => byId(crm.campaigns, CRM_CAMPAIGN_ID).name,
  },
  {
    path: `/campaigns/${CRM_CAMPAIGN_ID}`,
    heading: (crm) => byId(crm.campaigns, CRM_CAMPAIGN_ID).name ?? '',
    shows: (crm) => byId(crm.campaigns, CRM_CAMPAIGN_ID).subject,
  },
  {
    path: '/campaigns/email',
    heading: { en: 'New email campaign', ar: 'حملة بريد جديدة' },
    offers: (crm) => `${crm.segments[0].name} (4)`,
  },
  {
    path: `/campaigns/email?id=${CRM_DRAFT_CAMPAIGN_IDS.email}`,
    heading: { en: 'Edit email campaign', ar: 'تعديل حملة البريد' },
    filled: (crm) => byId(crm.campaigns, CRM_DRAFT_CAMPAIGN_IDS.email).subject,
  },
  {
    path: '/campaigns/sms',
    heading: { en: 'New SMS campaign', ar: 'حملة رسائل نصية جديدة' },
    offers: (crm) => `${crm.segments[0].name} (4)`,
  },
  {
    path: `/campaigns/sms?id=${CRM_DRAFT_CAMPAIGN_IDS.sms}`,
    heading: { en: 'Edit SMS campaign', ar: 'تعديل حملة الرسائل النصية' },
    filled: (crm) => byId(crm.campaigns, CRM_DRAFT_CAMPAIGN_IDS.sms).name,
  },
  {
    path: '/segments',
    heading: { en: 'Segments', ar: 'الشرائح' },
    shows: (crm) => crm.segments[0].name,
  },
  { path: '/segments/new', heading: { en: 'New segment', ar: 'شريحة جديدة' } },
  {
    path: `/segments/${CRM_SEGMENT_ID}`,
    heading: (crm) => byId(crm.segments, CRM_SEGMENT_ID).name ?? '',
    shows: (crm) => fullName(byId(crm.customers, CRM_CUSTOMER_ID)),
  },
  {
    path: '/templates',
    heading: { en: 'Templates library', ar: 'مكتبة القوالب' },
    shows: (crm) => crm.templates[0].name,
  },
  {
    path: '/feedback',
    heading: { en: 'Feedback and NPS', ar: 'الملاحظات ومؤشر الترشيح' },
    shows: (crm) => crm.feedback[0].comment,
  },
  {
    path: '/sales',
    heading: { en: 'Deals', ar: 'الصفقات' },
    shows: (crm) => byId(crm.deals, '7288').title,
  },
  {
    path: `/sales/deals/${CRM_DEAL_ID}`,
    heading: (crm) =>
      `${byId(crm.deals, CRM_DEAL_ID).title} ${crm.language === 'ar' ? 'مفتوحة' : 'Open'}`,
    shows: (crm) => byId(crm.deals, CRM_DEAL_ID).companyName,
  },
  {
    path: '/sales/leads',
    heading: { en: 'Leads', ar: 'العملاء المحتملون' },
    shows: (crm) => crm.leads[0].companyName,
  },
  {
    path: '/sales/leads/import',
    heading: { en: 'Import leads', ar: 'استيراد العملاء المحتملين' },
    shows: (crm) => crm.leadImports[0].fileName,
  },
  {
    path: '/sales/leads/call',
    heading: { en: 'Calling', ar: 'الاتصال' },
    shows: (crm) => crm.leads[0].notes,
  },
  {
    path: `/sales/leads/${CRM_LEAD_ID}`,
    heading: (crm) =>
      `${byId(crm.leads, CRM_LEAD_ID).companyName} ${
        crm.language === 'ar' ? 'قيد المحاولة' : 'Attempting'
      }`,
    shows: (crm) => byId(crm.leads, CRM_LEAD_ID).phone,
  },
  {
    path: '/sales/tasks',
    heading: { en: 'Tasks', ar: 'المهام' },
    // The signed in user's overdue call is with this lead.
    shows: (crm) => byId(crm.leads, '2466').companyName,
  },
  {
    path: '/sales/pipelines',
    heading: { en: 'Pipelines and stages', ar: 'مسارات المبيعات ومراحلها' },
    filled: (crm) => crm.pipelines[1].name,
  },
  {
    path: '/sales/contracts',
    heading: { en: 'Contracts', ar: 'العقود' },
    shows: (crm) => crm.contracts[0].plan,
  },
];

for (const language of MOBILE_LANGUAGES) {
  test.describe(`crm screens in ${language}`, () => {
    for (const screen of screens) {
      test(`${screen.path || '/'} opens with its heading and data`, async ({ page, context }) => {
        const unstubbed = await recordUnstubbedCalls(context);
        const failures = recordFailures(page);
        const crm = await stubCrm(page, { language });
        await page.goto(`${CRM_URL}${screen.path}`);

        await expect(page.locator('html')).toHaveAttribute(
          'dir',
          language === 'ar' ? 'rtl' : 'ltr'
        );
        const { heading } = screen;
        const drawn = typeof heading === 'function' ? heading(crm) : heading[language];
        await expectSmokeScreen(page, { ...screen, heading: drawn }, crm);
        if (screen.filled) {
          const fields = page.getByRole('main').last().getByRole('textbox');
          const values = () =>
            fields.evaluateAll((nodes) =>
              nodes.map((node) => (node instanceof HTMLInputElement ? node.value : ''))
            );
          await expect.poll(values).toContain(screen.filled(crm));
        }
        await expectNoUnstubbedCalls(page, unstubbed);
        await expectNoFailures(page, failures);
      });
    }

    test('/settings opens the crm page of the settings window', async ({ page, context }) => {
      const unstubbed = await recordUnstubbedCalls(context);
      const failures = recordFailures(page);
      const { settings } = await stubCrm(page, { language });
      await page.goto(`${CRM_URL}/settings`);

      const heading = language === 'ar' ? 'المراسلة' : 'Messaging';
      await expect(page.getByRole('heading', { name: heading, exact: true })).toBeVisible();
      const field = page.getByLabel(language === 'ar' ? 'البريد المُرسِل' : 'From email');
      await expect(field).toHaveValue(settings.fromEmail ?? '');
      await expectNoUnstubbedCalls(page, unstubbed);
      await expectNoFailures(page, failures);
    });
  });
}
