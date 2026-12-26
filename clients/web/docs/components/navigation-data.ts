import { getGuideModules, getGuidePages, guidePagePath } from '../lib/guide';
import { localPath, type DocLanguage } from '../lib/languages';
import { moduleName, strings } from '../lib/strings';

export type NavItem = {
  label: string;
  href: string;
  detail?: string;
  lang?: 'en'; // set when the label is English on a page in another language
};

export type NavGroup = {
  label: string;
  items: NavItem[];
};

const englishNavGroups: NavGroup[] = [
  {
    label: 'Build',
    items: [
      { label: 'Apps', href: '/apps/hub', detail: 'Run every business app from one workspace.' },
      {
        label: 'Getting started',
        href: '/getting-started/introduction',
        detail: 'Set up rtylr for your team.',
      },
      {
        label: 'Platform guide',
        href: '/platform/addons',
        detail: 'Understand the shared platform.',
      },
    ],
  },
  {
    label: 'Automate',
    items: [
      { label: 'Flow', href: '/apps/flow', detail: 'Turn repeatable work into clear workflows.' },
      {
        label: 'Integrations',
        href: '/platform/addons',
        detail: 'Connect the tools your business already uses.',
      },
      { label: 'API', href: '/api/overview', detail: 'Build on top of rtylr programmatically.' },
    ],
  },
  {
    label: 'Code',
    items: [
      { label: 'API overview', href: '/api/overview', detail: 'Test an authenticated request.' },
      { label: 'MCP', href: '/api/overview', detail: 'Connect agents and developer tools.' },
    ],
  },
  {
    label: 'Manage',
    items: [
      {
        label: 'Hub',
        href: '/apps/hub',
        detail: 'Manage your organization from the command center.',
      },
      {
        label: 'Multi-tenant architecture',
        href: '/getting-started/multi-tenant',
        detail: 'Understand organizations and tenants.',
      },
      { label: 'FAQ', href: '/faq', detail: 'Find answers to common questions.' },
    ],
  },
  {
    label: 'Resources',
    items: [
      { label: 'Documentation map', href: '/', detail: 'Find the right rtylr guide.' },
      { label: strings('en').guide, href: '/guide/', detail: strings('en').guideIntro },
      { label: 'FAQ', href: '/faq', detail: 'Find answers to common questions.' },
    ],
  },
];

const englishSidebarGroups: NavGroup[] = [
  {
    label: 'Getting Started',
    items: [
      { label: 'Introduction', href: '/getting-started/introduction' },
      { label: 'Quick Start', href: '/getting-started/quick-start' },
      { label: 'Multi-Tenant Architecture', href: '/getting-started/multi-tenant' },
    ],
  },
  {
    label: 'Apps',
    items: [
      { label: 'Hub', href: '/apps/hub' },
      { label: 'POS', href: '/apps/pos' },
      { label: 'ERP', href: '/apps/erp' },
      { label: 'HR', href: '/apps/hr' },
      { label: 'CRM', href: '/apps/crm' },
      { label: 'Finance', href: '/apps/finance' },
      { label: 'Flow', href: '/apps/flow' },
      { label: 'Insights', href: '/apps/insights' },
      { label: 'Store', href: '/apps/store' },
      { label: 'Support', href: '/apps/support' },
    ],
  },
  {
    label: 'Platform',
    items: [{ label: 'Addon System', href: '/platform/addons' }],
  },
  {
    label: 'API',
    items: [{ label: 'API Overview', href: '/api/overview' }],
  },
  {
    label: 'Help',
    items: [{ label: 'FAQ', href: '/faq' }],
  },
];

function guidePageItems(language: DocLanguage): NavItem[] {
  return getGuidePages().map(({ id, text }) => ({
    label: text[language].title,
    href: guidePagePath(language, id),
    detail: text[language].summary,
  }));
}

function englishDocsGroup(language: DocLanguage): NavGroup {
  return {
    label: strings(language).englishDocs,
    items: englishSidebarGroups.flatMap(({ items }) =>
      items.map(({ label, href }) => ({ label, href, lang: 'en' as const }))
    ),
  };
}

export function getNavGroups(language: DocLanguage): NavGroup[] {
  if (language === 'en') return englishNavGroups;
  return [
    { label: strings(language).guide, items: guidePageItems(language) },
    englishDocsGroup(language),
  ];
}

export function getSidebarGroups(language: DocLanguage): NavGroup[] {
  const guideGroups = getGuideModules().map(({ module, pages }) => ({
    label: strings(language).guideGroup(moduleName(language, module)),
    items: pages.map(({ id, text }) => ({
      label: text[language].title,
      href: guidePagePath(language, id),
    })),
  }));
  return language === 'en'
    ? [...englishSidebarGroups, ...guideGroups]
    : [...guideGroups, englishDocsGroup(language)];
}

const englishFooterGroups: NavGroup[] = [
  {
    label: 'Platform',
    items: [
      { label: 'Apps', href: '/apps/hub' },
      { label: 'API', href: '/api/overview' },
      { label: 'Addon system', href: '/platform/addons' },
    ],
  },
  {
    label: 'Capabilities',
    items: [
      { label: 'Getting started', href: '/getting-started/introduction' },
      { label: 'Multi-tenant', href: '/getting-started/multi-tenant' },
      { label: 'Flow', href: '/apps/flow' },
      { label: 'FAQ', href: '/faq' },
    ],
  },
  {
    label: 'Resources',
    items: [
      { label: 'Documentation', href: '/' },
      { label: 'rtylr.com', href: 'https://rtylr.com' },
    ],
  },
];

const ENGLISH_FOOTER_PAGES = ['/getting-started/introduction', '/api/overview', '/faq'];

export function getFooterGroups(language: DocLanguage): NavGroup[] {
  if (language === 'en') return englishFooterGroups;
  const text = strings(language);
  const englishDocs = englishDocsGroup(language);
  return [
    {
      ...englishDocs,
      items: englishDocs.items.filter(({ href }) => ENGLISH_FOOTER_PAGES.includes(href)),
    },
    {
      label: text.resources,
      items: [
        { label: text.guide, href: localPath(language, '/') },
        { label: 'rtylr.com', href: 'https://rtylr.com' },
      ],
    },
  ];
}
