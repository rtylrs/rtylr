/**
 * The registry of product pages and business-type pages.
 *
 * One entry per page that `components/SolutionPage` renders. The route file
 * under `pages/` is a one-line wrapper, the copy is `pages.<id>` in the
 * locale files, and the questions are `faq.<id>`. The animated mock each
 * page shows lives in `components/SolutionPage/demos.ts`, not here: the
 * footer imports this file on every page and must not drag the demos in. Nothing else may keep its
 * own list of these pages: the header, the footer, the workspace overview
 * and the tests all read this file, so a page cannot exist without being
 * linked, or be linked without existing.
 *
 * `product` pages describe a part of rtylr and emit SoftwareApplication
 * schema. `industry` pages describe how a kind of business uses the whole
 * thing and emit WebPage schema: a restaurant is not a software application.
 */
export type ProductId = 'pos' | 'erp' | 'crm' | 'hr' | 'finance' | 'flow' | 'insights' | 'caret';
export type IndustryId = 'restaurants' | 'retail' | 'services' | 'gyms';
export type SolutionId = ProductId | IndustryId;

export interface Solution {
  kind: 'product' | 'industry';
  /** Served path, with the trailing slash the canonical carries. */
  path: string;
  /** Accent colour, the same one the area uses on /workspace/. */
  color: string;
  /** schema.org applicationSubCategory. Products only. */
  subCategory?: string;
  /** Pages linked from the foot of this one. */
  related: SolutionId[];
}

export const SOLUTIONS: Record<SolutionId, Solution> = {
  pos: {
    kind: 'product',
    path: '/pos/',
    color: '#3b82f6',
    subCategory: 'Point of Sale Software',
    related: ['erp', 'crm', 'restaurants', 'retail'],
  },
  erp: {
    kind: 'product',
    path: '/erp/',
    color: '#64c5b9',
    subCategory: 'Inventory Management Software',
    related: ['pos', 'finance', 'retail', 'restaurants'],
  },
  crm: {
    kind: 'product',
    path: '/crm/',
    color: '#8b5cf6',
    subCategory: 'Customer Relationship Management Software',
    related: ['pos', 'finance', 'flow', 'services'],
  },
  hr: {
    kind: 'product',
    path: '/hr/',
    color: '#10b981',
    subCategory: 'Human Resources and Payroll Software',
    related: ['finance', 'flow', 'restaurants', 'gyms'],
  },
  finance: {
    kind: 'product',
    path: '/finance/',
    color: '#f59e0b',
    subCategory: 'Accounting and Invoicing Software',
    related: ['crm', 'erp', 'insights', 'services'],
  },
  flow: {
    kind: 'product',
    path: '/flow/',
    color: '#ef4444',
    subCategory: 'Project Management Software',
    related: ['crm', 'hr', 'finance', 'services'],
  },
  insights: {
    kind: 'product',
    path: '/insights/',
    color: '#6fa3db',
    subCategory: 'Business Intelligence Software',
    related: ['finance', 'pos', 'caret', 'erp'],
  },
  caret: {
    kind: 'product',
    path: '/caret/',
    color: '#131313',
    subCategory: 'AI Business Assistant',
    related: ['insights', 'flow', 'finance', 'crm'],
  },
  restaurants: {
    kind: 'industry',
    path: '/restaurants/',
    color: '#3b82f6',
    related: ['pos', 'erp', 'hr', 'retail'],
  },
  retail: {
    kind: 'industry',
    path: '/retail/',
    color: '#64c5b9',
    related: ['pos', 'erp', 'crm', 'restaurants'],
  },
  services: {
    kind: 'industry',
    path: '/services/',
    color: '#ef4444',
    related: ['flow', 'finance', 'crm', 'hr'],
  },
  gyms: {
    kind: 'industry',
    path: '/gyms/',
    color: '#10b981',
    related: ['hr', 'crm', 'finance', 'pos'],
  },
};

export const PRODUCT_IDS: ProductId[] = [
  'pos',
  'erp',
  'crm',
  'hr',
  'finance',
  'flow',
  'insights',
  'caret',
];

export const INDUSTRY_IDS: IndustryId[] = ['restaurants', 'retail', 'services', 'gyms'];
