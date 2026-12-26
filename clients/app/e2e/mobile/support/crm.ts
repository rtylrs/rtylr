import {
  encodeGetCampaignDetailResponse,
  encodeGetCampaignStatsResponse,
  encodeListCampaignsResponse,
  type Campaign,
  type CampaignStats,
} from '@voxire/voxie/crm/campaign/v1/types';
import {
  encodeGetCustomerResponse,
  encodeListCustomersResponse,
  type Customer,
} from '@voxire/voxie/crm/customer/v1/types';
import { encodeGetDashboardResponse } from '@voxire/voxie/crm/dashboard/v1/types';
import { encodeListFeedbackResponse, type Feedback } from '@voxire/voxie/crm/feedback/v1/types';
import {
  encodeGetLoyaltyConfigResponse,
  encodeListLoyaltyTiersResponse,
  encodeListLoyaltyTransactionsResponse,
  type LoyaltyConfig,
  type LoyaltyTier,
  type LoyaltyTransaction,
} from '@voxire/voxie/crm/loyalty/v1/types';
import {
  encodeGetDealBoardResponse,
  encodeGetDealResponse,
  encodeGetDealStatsResponse,
  encodeGetLeadResponse,
  encodeGetLeadStatsResponse,
  encodeGetSalesActivityResponse,
  encodeGetSalesTaskCountsResponse,
  encodeListActivitiesResponse,
  encodeListContractsResponse,
  encodeListDealsResponse,
  encodeListLeadFacetsResponse,
  encodeListLeadImportsResponse,
  encodeListLeadsResponse,
  encodeListPipelinesResponse,
  encodeListRepsResponse,
  encodeListSalesTasksResponse,
  encodeListStageDealsResponse,
  type Activity,
  type Contract,
  type Deal,
  type Lead,
  type LeadImport,
  type Pipeline,
  type SalesTask,
  type Stage,
} from '@voxire/voxie/crm/sales/v1/types';
import {
  encodeGetSegmentCustomersResponse,
  encodeGetSegmentDetailResponse,
  encodeListSegmentsResponse,
  type Segment,
} from '@voxire/voxie/crm/segment/v1/types';
import { encodeGetSettingsResponse, type Settings } from '@voxire/voxie/crm/settings/v1/types';
import { encodeListTemplatesResponse, type Template } from '@voxire/voxie/crm/template/v1/types';
import { encodeListInvoicesResponse } from '@voxire/voxie/finance/invoices/v1/types';
import { encodeGetBusinessResponse } from '@voxire/voxie/hub/business/v1/types';
import { encodeGetMySubscriptionResponse } from '@voxire/voxie/hub/subscription/v1/types';
import {
  encodeListCustomersResponse as encodeListSupportCustomersResponse,
  type Customer as SupportCustomer,
} from '@voxire/voxie/support/customer/v1/types';
import type { Page } from '../../fixtures';
import { dayFrom, inStatus, stubRead, type ReadAnswer } from './reads';
import { ALL_APP_IDS, PORTAL_URL, stubMobileSession, type MobileLanguage } from './session';
import {
  CRM_NOW,
  crmDay,
  dayOf,
  fullName,
  cents,
  moneyText,
  firstYearCents,
  crmCustomers,
  type CrmTimelineEntry,
  crmTimeline,
  crmTransactions,
  crmLoyaltyConfig,
  crmTiers,
  type CrmReward,
  crmRewards,
  crmSegments,
  crmCampaigns,
  crmTemplates,
  crmFeedback,
  crmSettings,
  type CrmRep,
  crmReps,
  crmPipelines,
  crmActivities,
  crmTasks,
  crmLeads,
  crmDeals,
  crmContracts,
  crmLeadImports,
  crmSupportCustomers,
  type CrmInvoice,
  crmInvoices,
} from './crmData';

export const CRM_URL = `${PORTAL_URL}/crm`;

export * from './crmData';

// The workspace a spec asks for.

export interface CrmOverrides {
  language?: MobileLanguage;
  session?: Omit<NonNullable<Parameters<typeof stubMobileSession>[2]>, 'language'>;
  /** The page's clock. `null` leaves the real one running. */
  now?: string | null;
  customers?: Customer[];
  timeline?: CrmTimelineEntry[];
  transactions?: LoyaltyTransaction[];
  loyaltyConfig?: LoyaltyConfig;
  tiers?: LoyaltyTier[];
  rewards?: CrmReward[];
  segments?: Segment[];
  campaigns?: Campaign[];
  templates?: Template[];
  feedback?: Feedback[];
  settings?: Settings;
  reps?: CrmRep[];
  pipelines?: Pipeline[];
  activities?: Activity[];
  tasks?: SalesTask[];
  leads?: Lead[];
  deals?: Deal[];
  contracts?: Contract[];
  leadImports?: LeadImport[];
  supportCustomers?: SupportCustomer[];
  invoices?: CrmInvoice[];
}

export type CrmWorkspace = Required<Omit<CrmOverrides, 'session' | 'now'>>;

function resolve(overrides: CrmOverrides): CrmWorkspace {
  const language = overrides.language ?? 'en';
  const activities = overrides.activities ?? crmActivities(language);
  const tasks = overrides.tasks ?? crmTasks(language);
  const customers = overrides.customers ?? crmCustomers(language);
  const segments = overrides.segments ?? crmSegments(language);
  return {
    language,
    activities,
    tasks,
    customers,
    timeline: overrides.timeline ?? crmTimeline(language),
    transactions: overrides.transactions ?? crmTransactions(language),
    loyaltyConfig: overrides.loyaltyConfig ?? crmLoyaltyConfig(),
    tiers: overrides.tiers ?? crmTiers(language),
    rewards: overrides.rewards ?? crmRewards(language),
    segments: segments.map((segment) => ({
      ...segment,
      customerCount: segment.customerCount ?? String(inSegment(segment, customers).length),
    })),
    campaigns: overrides.campaigns ?? crmCampaigns(language),
    templates: overrides.templates ?? crmTemplates(language),
    feedback: overrides.feedback ?? crmFeedback(language),
    settings: overrides.settings ?? crmSettings(),
    reps: overrides.reps ?? crmReps(language),
    pipelines: overrides.pipelines ?? crmPipelines(language),
    leads: overrides.leads ?? crmLeads(language, activities, tasks),
    deals: overrides.deals ?? crmDeals(language, activities, tasks),
    contracts: overrides.contracts ?? crmContracts(language),
    leadImports: overrides.leadImports ?? crmLeadImports(),
    supportCustomers: overrides.supportCustomers ?? crmSupportCustomers(language),
    invoices: overrides.invoices ?? crmInvoices(language),
  };
}

// The rules the server applies to its lists.

const text = (url: URL, name: string): string => url.searchParams.get(name) ?? '';
/** A number, or `undefined` when the URL leaves it out. */
const number = (url: URL, name: string): number | undefined =>
  text(url, name) === '' ? undefined : Number(text(url, name));
const sum = (values: number[]): number => values.reduce((total, value) => total + value, 0);

/** The rows a list asks for with `limit` and `offset`, never more than `max`. */
function byLimit<T>(rows: T[], url: URL, size: number, max: number) {
  const asked = number(url, 'limit') ?? 0;
  const limit = asked > 0 ? Math.min(asked, max) : size;
  const offset = Math.max(number(url, 'offset') ?? 0, 0);
  return { rows: rows.slice(offset, offset + limit), limit, offset };
}

/** The rows a list asks for with `page` and `page_size`: 20 unless told, 100 at most. */
function byNumberedPage<T>(rows: T[], url: URL, outOfRange: 20 | 100 = 20) {
  const page = Math.max(number(url, 'page') ?? 1, 1);
  const asked = number(url, 'page_size') ?? 0;
  const pageSize = asked < 1 ? 20 : asked > 100 ? outOfRange : asked;
  return { rows: rows.slice((page - 1) * pageSize, page * pageSize), page, pageSize };
}

/** The rows after the one `cursor` names. The cursor is the id of the last row served. */
function byCursor<T extends { id?: string }>(rows: T[], url: URL, size = 50, max = 200) {
  const asked = number(url, 'limit') ?? 0;
  const limit = asked > 0 ? Math.min(asked, max) : size;
  const start = rows.findIndex((row) => row.id === text(url, 'cursor')) + 1;
  const page = rows.slice(start, start + limit);
  const nextCursor = start + limit < rows.length ? (page[page.length - 1]?.id ?? '') : '';
  return { rows: page, nextCursor };
}

/** Rows whose rep is `assigned_to`. `0` stands for nobody. */
const forRep = <T extends { assignedTo?: string }>(rows: T[], url: URL): T[] => {
  const rep = text(url, 'assigned_to');
  return rep === '' ? rows : rows.filter((row) => (row.assignedTo ?? '0') === rep);
};

const holds = (value: string | undefined, search: string): boolean =>
  (value ?? '').toLowerCase().includes(search.trim().toLowerCase());

/** Whole words are matched from their start, and every word typed has to be found. */
function matchingCustomers(rows: Customer[], url: URL): Customer[] {
  const search = text(url, 'search').trim().toLowerCase();
  const words = (value: string): string[] =>
    value
      .toLowerCase()
      .split(/[^\p{L}\p{N}]+/u)
      .filter(Boolean);
  const found = (row: Customer): boolean => {
    if (row.email === search || row.phone === search) return true;
    const own = words(`${fullName(row)} ${row.email ?? ''} ${row.phone ?? ''}`);
    const asked = words(search);
    return asked.length > 0 && asked.every((word) => own.some((part) => part.startsWith(word)));
  };
  const [tier, tag] = [text(url, 'tier'), text(url, 'tag')];
  return rows.filter(
    (row) =>
      (!search || found(row)) &&
      (!tier || row.loyaltyTier === tier) &&
      (!tag || (row.tags ?? []).includes(tag))
  );
}

/** Active customers every rule of the segment holds for. A rule it cannot read is left out. */
function inSegment(segment: Segment, customers: Customer[]): Customer[] {
  const { rules = [] } = JSON.parse(segment.filters || '{}') as { rules?: string[] };
  const passes = (row: Customer, rule: string): boolean => {
    const [field, operator, ...rest] = rule.split(' ');
    const value = rest.join(' ');
    if (field === 'tier') {
      const same = row.loyaltyTier === value.toLowerCase();
      return operator === '=' ? same : operator === '!=' ? !same : true;
    }
    const amounts: Record<string, number> = {
      totalSpent: row.totalSpent ?? 0,
      visits: Number(row.visitCount ?? 0),
      loyaltyPoints: Number(row.loyaltyPoints ?? 0),
    };
    const [own, asked] = [amounts[field], Number(value)];
    if (own === undefined) return true;
    if (operator === '>') return own > asked;
    if (operator === '<') return own < asked;
    return operator === '=' ? own === asked : own !== asked;
  };
  return customers.filter((row) => row.isActive && rules.every((rule) => passes(row, rule)));
}

const LEAD_STATUSES = ['new', 'attempting', 'connected', 'nurture', 'qualified', 'disqualified'];
const REACHED = ['connected', 'callback', 'meeting_booked', 'not_interested'];

/** `overdue`, `today`, `due` and `upcoming` against the day the screen sends. */
function dueIn(window: string, date: string | undefined, today: string): boolean {
  if (window === '') return true;
  if (window === 'none') return !date;
  if (!date) return false;
  if (window === 'scheduled') return true;
  if (window === 'overdue') return date < today;
  if (window === 'today') return date === today;
  return window === 'due' ? date <= today : date > today;
}

const todayFor = (url: URL): string => text(url, 'today') || crmDay();

/** Every filter of the leads list except the status, which the counts ignore. */
function matchingLeads(rows: Lead[], url: URL): Lead[] {
  const list = (name: string): string[] => text(url, name).split(',').filter(Boolean);
  const set = (name: string): string[] => JSON.parse(text(url, name) || '[]') as string[];
  const oneOf = (values: string[], value: string | undefined): boolean =>
    values.length === 0 || values.includes(value ?? '');
  const has = (name: string, value: string | undefined): boolean =>
    text(url, name) === '' || (text(url, name) === 'yes') === Boolean(value);
  const between = (name: string, value: number): boolean =>
    value >= (number(url, `${name}_min`) ?? -Infinity) &&
    value <= (number(url, `${name}_max`) ?? Infinity);
  const during = (name: string, value: string | undefined): boolean => {
    const [from, to] = [text(url, `${name}_from`), text(url, `${name}_to`)];
    if (!from && !to) return true;
    const day = dayOf(value);
    return day !== '' && (!from || day >= from) && (!to || day <= to);
  };
  const search = text(url, 'search').trim();
  const digits = search.replace(/\D/g, '');
  const local = digits.replace(/^0+/, '');
  const dialled = local.length >= 7 ? local : digits;
  const found = (row: Lead): boolean =>
    [row.companyName, fullName(row), row.email, row.jobTitle].some((value) =>
      holds(value, search)
    ) ||
    (dialled.length >= 3 && (row.phone ?? '').replace(/\D/g, '').includes(dialled));
  return rows.filter(
    (row) =>
      oneOf(list('reps'), row.assignedTo ?? '0') &&
      oneOf(set('sources'), row.source) &&
      oneOf(set('industries'), row.industry) &&
      oneOf(set('sizes'), row.size) &&
      oneOf(set('countries'), row.country) &&
      oneOf(set('cities'), row.city) &&
      oneOf(list('billing'), row.billing) &&
      (!number(url, 'import_id') || row.importBatchId === text(url, 'import_id')) &&
      dueIn(text(url, 'follow_up'), row.nextFollowUp, todayFor(url)) &&
      has('has_phone', row.phone) &&
      has('has_email', row.email) &&
      has('has_website', row.website) &&
      has('has_linkedin', row.linkedin) &&
      has('has_company', row.companyName) &&
      has('has_value', cents(row.value) > 0 ? row.value : '') &&
      has('contacted', row.lastActivityAt) &&
      between('attempts', row.attemptCount ?? 0) &&
      between('value', cents(row.value) / 100) &&
      during('created', row.createdAt) &&
      during('active', row.lastActivityAt) &&
      (!search || found(row))
  );
}

/** Sorted by a key, then by id in the same direction. */
function sortedBy<T extends { id?: string }>(
  rows: T[],
  key: (row: T) => string | number,
  direction: 'up' | 'down'
): T[] {
  const sign = direction === 'up' ? 1 : -1;
  return [...rows].sort((a, b) => {
    const [left, right] = [key(a), key(b)];
    if (left !== right) return left < right ? -sign : sign;
    return sign * (Number(a.id) - Number(b.id));
  });
}

function sortedLeads(rows: Lead[], sort: string): Lead[] {
  if (sort === 'follow_up') return sortedBy(rows, (row) => row.nextFollowUp ?? '9999-12-31', 'up');
  if (sort === 'recent_activity')
    return sortedBy(rows, (row) => Number(row.lastActivityAt ?? 1), 'down');
  if (sort === 'company') return sortedBy(rows, (row) => row.companyName ?? '', 'up');
  return sortedBy(rows, (row) => Number(row.createdAt), 'down');
}

function leadStats(crm: CrmWorkspace, url: URL) {
  const today = todayFor(url);
  const leads = matchingLeads(crm.leads, url);
  const open = leads.filter((row) => !['qualified', 'disqualified'].includes(row.status ?? ''));
  const reps = text(url, 'reps').split(',').filter(Boolean);
  const calls = crm.activities.filter(
    (row) =>
      row.type === 'call' &&
      dayOf(row.occurredAt) >= today &&
      (reps.length === 0 || reps.includes(row.createdBy ?? ''))
  );
  return {
    byStatus: LEAD_STATUSES.map((status) => ({
      status,
      count: leads.filter((row) => row.status === status).length,
    })),
    followUpsOverdue: open.filter((row) => dueIn('overdue', row.nextFollowUp, today)).length,
    followUpsToday: open.filter((row) => dueIn('today', row.nextFollowUp, today)).length,
    callsToday: calls.length,
    connectedToday: calls.filter((row) => REACHED.includes(row.outcome ?? '')).length,
    convertedThisMonth: leads.filter((row) => dayOf(row.convertedAt) >= `${today.slice(0, 7)}-01`)
      .length,
  };
}

function leadFacets(leads: Lead[]) {
  const values = (key: 'source' | 'industry' | 'size' | 'country' | 'city'): string[] =>
    [...new Set(leads.map((row) => row[key] ?? '').filter(Boolean))].sort();
  return {
    sources: values('source'),
    industries: values('industry'),
    sizes: values('size'),
    countries: values('country'),
    cities: values('city'),
  };
}

/** Every filter of the deals list and board except the stage and the status. */
function matchingDeals(rows: Deal[], url: URL): Deal[] {
  const [pipeline, search] = [text(url, 'pipeline_id'), text(url, 'search')];
  return forRep(rows, url).filter(
    (row) =>
      (!pipeline || row.pipelineId === pipeline) &&
      (!search.trim() ||
        [row.title, row.companyName, row.contactName].some((value) => holds(value, search)))
  );
}

function sortedDeals(rows: Deal[], sort: string): Deal[] {
  if (sort === 'close_date')
    return sortedBy(rows, (row) => row.expectedCloseDate ?? '9999-12-31', 'up');
  if (sort === 'value') return sortedBy(rows, firstYearCents, 'down');
  return sortedBy(rows, (row) => Number(row.createdAt), 'down');
}

/** The pipeline the URL names, else the default one, else the first. */
const chosenPipeline = (crm: CrmWorkspace, url: URL): Pipeline | undefined => {
  const id = text(url, 'pipeline_id');
  if (id) return crm.pipelines.find((row) => row.id === id);
  return crm.pipelines.find((row) => row.isDefault) ?? crm.pipelines[0];
};

function dealBoard(crm: CrmWorkspace, url: URL) {
  const pipeline = chosenPipeline(crm, url);
  if (!pipeline) return null;
  const deals = matchingDeals(crm.deals, url).filter((row) => row.pipelineId === pipeline.id);
  const column = (stage: Stage) => {
    const own = deals.filter((row) => row.stageId === stage.id);
    const amount = sum(own.map(firstYearCents));
    return {
      stage,
      deals: own.length,
      amount: moneyText(amount),
      weightedAmount: moneyText(Math.trunc((amount * (stage.probability ?? 0)) / 100)),
    };
  };
  return { pipeline, columns: (pipeline.stages ?? []).map(column) };
}

/** Open stages now, and the deals closed in the last 90 days. */
function dealStats(crm: CrmWorkspace, url: URL) {
  const board = dealBoard(crm, url);
  if (!board) return null;
  const today = todayFor(url);
  const open = board.columns.filter(({ stage }) => stage.kind === 'open');
  const closed = matchingDeals(crm.deals, url).filter(
    (row) =>
      row.pipelineId === board.pipeline.id &&
      row.status !== 'open' &&
      dayOf(row.closedAt) >= dayFrom(today, -90)
  );
  const won = closed.filter((row) => row.status === 'won');
  const thisMonth = won.filter((row) => dayOf(row.closedAt) >= `${today.slice(0, 7)}-01`);
  const daysToWin = won.map(
    (row) => (Date.parse(dayOf(row.closedAt)) - Date.parse(dayOf(row.createdAt))) / 86_400_000
  );
  const average = (values: number[]): number =>
    values.length > 0 ? sum(values) / values.length : 0;
  return {
    openDeals: sum(open.map((column) => column.deals)),
    openAmount: moneyText(sum(open.map((column) => cents(column.amount)))),
    weightedAmount: moneyText(sum(open.map((column) => cents(column.weightedAmount)))),
    wonThisMonth: thisMonth.length,
    wonAmountThisMonth: moneyText(sum(thisMonth.map(firstYearCents))),
    winRate: average(closed.map((row) => (row.status === 'won' ? 100 : 0))),
    closedDeals: closed.length,
    averageDaysToWin: Math.round(average(daysToWin) * 10) / 10,
    averageWonAmount: moneyText(Math.trunc(average(won.map(firstYearCents)))),
  };
}

/** Tasks with who they are about, in the order of their tab. */
function salesTasks(crm: CrmWorkspace, url: URL): SalesTask[] {
  const [lead, deal] = [number(url, 'lead_id'), number(url, 'deal_id')];
  const rows = forRep(crm.tasks, url)
    .filter(
      (row) => (!lead || Number(row.leadId) === lead) && (!deal || Number(row.dealId) === deal)
    )
    .map((row) => {
      const about = crm.leads.find(({ id }) => id !== undefined && id === row.leadId);
      return {
        ...row,
        leadName: fullName(about),
        companyName: about?.companyName ?? '',
        phone: about?.phone ?? '',
        dealTitle: crm.deals.find(({ id }) => id !== undefined && id === row.dealId)?.title ?? '',
      };
    });
  if (text(url, 'scope') === 'completed') {
    const done = rows.filter((row) => row.completedAt);
    return sortedBy(done, (row) => Number(row.completedAt), 'down');
  }
  const open = rows.filter(
    (row) => !row.completedAt && dueIn(text(url, 'due'), row.dueDate, todayFor(url))
  );
  return sortedBy(open, (row) => row.dueDate ?? '', 'up');
}

/** One entry a day, and the reps by calls, then deals won, then amount. */
function salesActivity(crm: CrmWorkspace, url: URL) {
  const asked = number(url, 'days') ?? 0;
  const length = [7, 30, 90].includes(asked) ? asked : 30;
  const first = dayFrom(todayFor(url), 1 - length);
  const rep = text(url, 'assigned_to');
  const calls = crm.activities.filter(
    (row) =>
      row.type === 'call' && dayOf(row.occurredAt) >= first && (!rep || row.createdBy === rep)
  );
  const leads = forRep(crm.leads, url);
  const added = leads.filter((row) => dayOf(row.createdAt) >= first);
  const qualified = leads.filter((row) => dayOf(row.convertedAt) >= first);
  const closed = forRep(crm.deals, url).filter(
    (row) => row.status !== 'open' && dayOf(row.closedAt) >= first
  );
  const reached = (rows: Activity[]): number =>
    rows.filter((row) => REACHED.includes(row.outcome ?? '')).length;
  const inStatusOf = (rows: Deal[], status: string): Deal[] =>
    rows.filter((row) => row.status === status);
  const totals = (own: { calls: Activity[]; qualified: Lead[]; closed: Deal[] }) => ({
    calls: own.calls.length,
    reached: reached(own.calls),
    leadsQualified: own.qualified.length,
    dealsWon: inStatusOf(own.closed, 'won').length,
    dealsLost: inStatusOf(own.closed, 'lost').length,
    wonAmount: moneyText(sum(inStatusOf(own.closed, 'won').map(firstYearCents))),
  });
  const people = new Set([
    ...calls.map((row) => row.createdBy ?? '0'),
    ...[...qualified, ...closed].map((row) => row.assignedTo ?? '0'),
  ]);
  const reps = [...people]
    .map((repId) => ({
      repId,
      ...totals({
        calls: calls.filter((row) => (row.createdBy ?? '0') === repId),
        qualified: qualified.filter((row) => (row.assignedTo ?? '0') === repId),
        closed: closed.filter((row) => (row.assignedTo ?? '0') === repId),
      }),
    }))
    .sort(
      (a, b) =>
        b.calls - a.calls ||
        b.dealsWon - a.dealsWon ||
        cents(b.wonAmount) - cents(a.wonAmount) ||
        Number(a.repId) - Number(b.repId)
    );
  return {
    ...totals({ calls, qualified, closed }),
    leadsAdded: added.length,
    reps,
    days: Array.from({ length }, (_, index) => {
      const date = dayFrom(first, index);
      const own = calls.filter((row) => dayOf(row.occurredAt) === date);
      return {
        date,
        calls: own.length,
        reached: reached(own),
        leadsAdded: added.filter((row) => dayOf(row.createdAt) === date).length,
        dealsWon: inStatusOf(closed, 'won').filter((row) => dayOf(row.closedAt) === date).length,
      };
    }),
  };
}

/** Active customers who earned points or came at least once, by points then visits. */
function loyaltyMembers(customers: Customer[], url: URL) {
  const members = customers
    .filter((row) => row.isActive && (Number(row.loyaltyPoints) > 0 || Number(row.visitCount) > 0))
    .sort(
      (a, b) =>
        Number(b.loyaltyPoints) - Number(a.loyaltyPoints) ||
        Number(b.visitCount) - Number(a.visitCount)
    );
  // The server takes the first byte of each word, which is not a letter in Arabic.
  const initial = (word: string): string =>
    String.fromCharCode(new TextEncoder().encode(word)[0]).toUpperCase();
  return byLimit(members, url, 50, 200).rows.map((row) => ({
    id: Number(row.id),
    name: fullName(row),
    initials: fullName(row).split(/\s+/).slice(0, 2).map(initial).join(''),
    points: Number(row.loyaltyPoints ?? 0),
    tier: row.loyaltyTier ?? 'bronze',
    visits: Number(row.visitCount ?? 0),
    joined_at: row.createdAt,
    last_active: row.lastVisitAt ?? row.createdAt,
  }));
}

// The endpoints without a contract send plain JSON, with numbers for ids.

const plainEntry = (row: CrmTimelineEntry) => ({
  id: Number(row.id),
  customer_id: Number(row.customerId),
  type: row.type,
  description: row.description,
  metadata: {},
  created_at: row.createdAt,
});

/** A customer with their history. The profile and the export name the two lists differently. */
function customerHistory(crm: CrmWorkspace, id: number, forExport: boolean): object | null {
  const row = crm.customers.find((customer) => Number(customer.id) === id);
  if (!row) return null;
  const customer = {
    id,
    owner_id: Number(row.ownerId),
    first_name: row.firstName,
    last_name: row.lastName,
    email: row.email,
    phone: row.phone,
    date_of_birth: row.dateOfBirth ?? null,
    gender: row.gender ?? '',
    address: row.address ?? '',
    city: row.city ?? '',
    country: row.country ?? '',
    loyalty_points: Number(row.loyaltyPoints ?? 0),
    total_spent: row.totalSpent ?? 0,
    visit_count: Number(row.visitCount ?? 0),
    last_visit_at: row.lastVisitAt ?? null,
    loyalty_tier: row.loyaltyTier,
    tags: row.tags ?? [],
    notes: row.notes ?? '',
    consent: row.consent ?? {},
    is_active: row.isActive ?? false,
    created_at: row.createdAt,
    updated_at: row.updatedAt,
  };
  const transactions = crm.transactions
    .filter((entry) => Number(entry.customerId) === id)
    .map((entry) => ({
      id: Number(entry.id),
      customer_id: id,
      type: entry.type,
      points: Number(entry.points),
      balance_before: Number(entry.balanceBefore),
      balance_after: Number(entry.balanceAfter),
      description: entry.description,
      created_at: entry.createdAt,
    }));
  const timeline = crm.timeline.filter((entry) => Number(entry.customerId) === id).map(plainEntry);
  return forExport
    ? { customer, transactions, timeline }
    : {
        customer,
        loyalty_transactions: transactions,
        recent_visits: timeline.slice(0, 100),
      };
}

const statsOf = (campaign: Campaign): CampaignStats => ({
  campaignId: campaign.id,
  audienceCount: campaign.audienceCount,
  sentCount: campaign.sentCount,
  deliveredCount: campaign.deliveredCount,
  openedCount: campaign.openedCount,
  clickedCount: campaign.clickedCount,
  bouncedCount: '0',
  failedCount: '0',
});

type Read = (path: string, answer: ReadAnswer) => Promise<void>;

async function stubSales(read: Read, crm: CrmWorkspace): Promise<void> {
  const sales = (path: string, answer: ReadAnswer) => read(`/crm/sales/v1${path}`, answer);
  const timeline = (url: URL, own: (row: Activity) => boolean) => {
    const rows = sortedBy(crm.activities.filter(own), (row) => Number(row.occurredAt), 'down');
    const page = byCursor(rows, url);
    return encodeListActivitiesResponse({ activities: page.rows, nextCursor: page.nextCursor });
  };

  await sales('/reps', () => encodeListRepsResponse({ reps: crm.reps }));
  await sales('/leads', (url) => {
    const statuses = text(url, 'statuses').split(',').filter(Boolean);
    const rows = matchingLeads(crm.leads, url).filter(
      (row) => statuses.length === 0 || statuses.includes(row.status ?? '')
    );
    const page = byCursor(sortedLeads(rows, text(url, 'sort')), url);
    return encodeListLeadsResponse({
      leads: page.rows,
      nextCursor: page.nextCursor,
      total: rows.length,
    });
  });
  await sales('/leads/stats', (url) => encodeGetLeadStatsResponse(leadStats(crm, url)));
  await sales('/leads/facets', () => encodeListLeadFacetsResponse(leadFacets(crm.leads)));
  await sales('/leads/:id', (_url, id) => {
    const lead = crm.leads.find((row) => row.id === id);
    return lead ? encodeGetLeadResponse({ lead }) : null;
  });
  await sales('/leads/:id/activities', (url, id) =>
    crm.leads.some((row) => row.id === id) ? timeline(url, (row) => row.leadId === id) : null
  );
  await sales('/lead-imports', () => encodeListLeadImportsResponse({ imports: crm.leadImports }));
  await sales('/tasks', (url) => {
    const page = byCursor(salesTasks(crm, url), url);
    return encodeListSalesTasksResponse({ tasks: page.rows, nextCursor: page.nextCursor });
  });
  await sales('/tasks/counts', (url) => {
    const open = forRep(crm.tasks, url).filter((row) => !row.completedAt);
    const count = (window: string): number =>
      open.filter((row) => dueIn(window, row.dueDate, todayFor(url))).length;
    return encodeGetSalesTaskCountsResponse({
      overdue: count('overdue'),
      dueToday: count('today'),
      upcoming: count('upcoming'),
    });
  });
  await sales('/activity', (url) => encodeGetSalesActivityResponse(salesActivity(crm, url)));
  await sales('/pipelines', () => encodeListPipelinesResponse({ pipelines: crm.pipelines }));
  await sales('/deals', (url) => {
    const [stage, statuses] = [
      text(url, 'stage_id'),
      text(url, 'statuses').split(',').filter(Boolean),
    ];
    const rows = matchingDeals(crm.deals, url).filter(
      (row) =>
        (!stage || row.stageId === stage) &&
        (statuses.length === 0 || statuses.includes(row.status ?? ''))
    );
    const page = byCursor(sortedDeals(rows, text(url, 'sort')), url);
    return encodeListDealsResponse({
      deals: page.rows,
      nextCursor: page.nextCursor,
      total: rows.length,
    });
  });
  await sales('/deals/board', (url) => {
    const board = dealBoard(crm, url);
    return board && encodeGetDealBoardResponse(board);
  });
  await sales('/deals/stats', (url) => {
    const stats = dealStats(crm, url);
    return stats && encodeGetDealStatsResponse(stats);
  });
  await sales('/deals/:id', (_url, id) => {
    const deal = crm.deals.find((row) => row.id === id);
    if (!deal) return null;
    const own = crm.contracts.filter((row) => row.dealId === id);
    const [contract] = own.sort((a, b) => Number(b.id) - Number(a.id));
    return encodeGetDealResponse({ deal, contract });
  });
  await sales('/deals/:id/activities', (url, id) => {
    const deal = crm.deals.find((row) => row.id === id);
    if (!deal) return null;
    return timeline(
      url,
      (row) => row.dealId === id || (deal.leadId !== undefined && row.leadId === deal.leadId)
    );
  });
  await sales('/stages/:id/deals', (url, id) => {
    const known = crm.pipelines.some(({ stages }) => stages?.some((stage) => stage.id === id));
    if (!known) return null;
    const rows = matchingDeals(crm.deals, url).filter((row) => row.stageId === id);
    const page = byCursor(sortedDeals(rows, ''), url);
    return encodeListStageDealsResponse({ deals: page.rows, nextCursor: page.nextCursor });
  });
  await sales('/contracts', (url) => {
    const signed = text(url, 'signed');
    const rows = crm.contracts.filter(
      (row) => signed === '' || Boolean(row.signedAt) === (signed === 'true')
    );
    const page = byLimit(rows, url, 20, 100);
    return encodeListContractsResponse({
      contracts: page.rows,
      total: rows.length,
      limit: page.limit,
      offset: page.offset,
    });
  });
}

async function stubCustomers(read: Read, crm: CrmWorkspace): Promise<void> {
  const active = crm.customers.filter((row) => row.isActive);

  await read('/crm/dashboard/v1/dashboard', () =>
    encodeGetDashboardResponse({
      totalCustomers: String(active.length),
      newThisMonth: String(
        crm.customers.filter((row) => (row.createdAt ?? '') >= `${crmDay().slice(0, 7)}-01`).length
      ),
      activeLoyaltyMembers: String(active.filter((row) => Number(row.loyaltyPoints) > 0).length),
      topCustomers: [...active]
        .sort((a, b) => (b.totalSpent ?? 0) - (a.totalSpent ?? 0))
        .slice(0, 10)
        .map(({ id, firstName, lastName, email, totalSpent, loyaltyPoints, loyaltyTier }) => ({
          id,
          firstName,
          lastName,
          email,
          totalSpent,
          loyaltyPoints,
          loyaltyTier,
        })),
    })
  );
  await read('/crm/customer/v1/customers', (url) => {
    const found = matchingCustomers(crm.customers, url);
    const { rows, page, pageSize } = byNumberedPage(found, url);
    return encodeListCustomersResponse({
      customers: rows,
      total: String(found.length),
      page: String(page),
      pageSize: String(pageSize),
    });
  });
  await read('/crm/customer/v1/customers/:id', (_url, id) => {
    const customer = crm.customers.find((row) => row.id === id);
    return customer ? encodeGetCustomerResponse({ customer }) : null;
  });
  await read('/crm/customers/detail/full', (url) =>
    customerHistory(crm, number(url, 'id') ?? 0, false)
  );
  await read('/crm/customers/export', (url) =>
    customerHistory(crm, number(url, 'customer_id') ?? 0, true)
  );
  await read('/crm/customers/timeline', (url) => {
    const own = crm.timeline.filter((row) => row.customerId === text(url, 'customer_id'));
    const { rows, nextCursor } = byCursor(own, url, 100, 100);
    return {
      entries: rows.map(plainEntry),
      ...(nextCursor && { next_cursor: nextCursor }),
    };
  });

  await read('/crm/segment/v1/segments', () =>
    encodeListSegmentsResponse({ segments: crm.segments.slice(0, 100) })
  );
  await read('/crm/segment/v1/segments/:id', (_url, id) => {
    const segment = crm.segments.find((row) => row.id === id);
    return segment
      ? encodeGetSegmentDetailResponse({ segment, customers: inSegment(segment, crm.customers) })
      : null;
  });
  await read('/crm/segment/v1/segments/:id/customers', (url, id) => {
    const segment = crm.segments.find((row) => row.id === id);
    if (!segment) return null;
    const members = inSegment(segment, crm.customers);
    const { rows, page, pageSize } = byNumberedPage(members, url);
    return encodeGetSegmentCustomersResponse({
      customers: rows,
      total: String(members.length),
      page: String(page),
      pageSize: String(pageSize),
    });
  });

  await read('/crm/loyalty/v1/config', () =>
    encodeGetLoyaltyConfigResponse({ config: crm.loyaltyConfig })
  );
  await read('/crm/loyalty/v1/tiers', () => encodeListLoyaltyTiersResponse({ tiers: crm.tiers }));
  await read('/crm/loyalty/v1/transactions', (url) => {
    const customer = number(url, 'customer_id') ?? 0;
    const own = crm.transactions.filter((row) => !customer || Number(row.customerId) === customer);
    const { rows, page, pageSize } = byNumberedPage(own, url, 100);
    return encodeListLoyaltyTransactionsResponse({
      transactions: rows,
      total: String(own.length),
      page: String(page),
      pageSize: String(pageSize),
    });
  });
  await read('/crm/loyalty/members', (url) => ({ members: loyaltyMembers(crm.customers, url) }));
  await read('/crm/loyalty/rewards', (url) => ({
    rewards: crm.rewards.filter((row) => row.active || text(url, 'active_only') !== 'true'),
  }));
}

async function stubOutreach(read: Read, crm: CrmWorkspace): Promise<void> {
  const campaignFor = (id: string): Campaign | undefined =>
    crm.campaigns.find((row) => row.id === id);

  await read('/crm/campaign/v1/campaigns', (url) => {
    const found = inStatus(crm.campaigns, url);
    const { rows, limit, offset } = byLimit(found, url, 20, 100);
    return encodeListCampaignsResponse({
      campaigns: rows,
      total: String(found.length),
      limit: String(limit),
      offset: String(offset),
    });
  });
  await read('/crm/campaign/v1/campaigns/stats', (url) => {
    const campaign = campaignFor(text(url, 'campaign_id'));
    return campaign ? encodeGetCampaignStatsResponse({ stats: statsOf(campaign) }) : null;
  });
  await read('/crm/campaign/v1/campaigns/:id', (_url, id) => {
    const campaign = campaignFor(id);
    return campaign
      ? encodeGetCampaignDetailResponse({ campaign, stats: statsOf(campaign) })
      : null;
  });
  await read('/crm/campaigns/audience', (url) => {
    const id = text(url, 'segment_id');
    const segment = crm.segments.find((row) => row.id === id);
    if (id && !segment) return null;
    const members = segment
      ? inSegment(segment, crm.customers)
      : crm.customers.filter((row) => row.isActive);
    const eligible = members.filter((row) => row.email && row.consent?.marketing);
    return { eligible: eligible.length, total: members.length };
  });
  await read('/crm/template/v1/templates', () =>
    encodeListTemplatesResponse({ templates: crm.templates })
  );
  await read('/crm/feedback/v1/feedback', (url) => {
    const { rows, page, pageSize } = byNumberedPage(crm.feedback, url, 100);
    return encodeListFeedbackResponse({
      feedback: rows,
      total: crm.feedback.length,
      page,
      pageSize,
    });
  });
  await read('/crm/settings/v1/settings', () =>
    encodeGetSettingsResponse({ settings: crm.settings })
  );
}

/** What the profile asks other modules for: support tickets and unpaid invoices. */
async function stubNeighbours(read: Read, crm: CrmWorkspace): Promise<void> {
  await read('/support/customer/v1/customers', (url) => {
    const { rows, page, pageSize } = byNumberedPage(crm.supportCustomers, url);
    return encodeListSupportCustomersResponse({
      customers: rows,
      total: crm.supportCustomers.length,
      page,
      pageSize,
    });
  });
  await read('/finance/invoices/v1/invoices', (url) => {
    const customer = text(url, 'customer_id');
    const own = crm.invoices.filter((row) => !customer || row.customerId === customer);
    const page = number(url, 'page') ?? 1;
    const pageSize = Math.min(number(url, 'page_size') ?? 50, 500);
    return encodeListInvoicesResponse({
      invoices: own.slice((page - 1) * pageSize, page * pageSize).map((row) => row.invoice),
      page,
      pageSize,
      hasMore: page * pageSize < own.length,
    });
  });
}

/**
 * Signs in and answers every read the CRM screens make. Call before `page.goto`.
 *
 * Pass a dataset to replace it, and the figures worked out from it follow. To
 * replace one endpoint, call `page.route` or `stubRead` for it afterwards: the
 * last one wins. Writes are not answered, so a spec stubs the ones it makes.
 */
export async function stubCrm(page: Page, overrides: CrmOverrides = {}): Promise<CrmWorkspace> {
  const crm = resolve(overrides);
  const { session, now = CRM_NOW } = overrides;
  await stubMobileSession(page, page.context(), { ...session, language: crm.language });
  if (now !== null) await page.clock.install({ time: now });

  const read: Read = (path, answer) => stubRead(page, path, answer);
  await read('/hub/subscription/v1/my', () =>
    encodeGetMySubscriptionResponse({
      subscription: {
        id: '1',
        planName: 'Business',
        planSlug: 'business',
        apps: session?.appIds ?? ALL_APP_IDS,
        status: 'active',
        seatCount: 5,
      },
    })
  );
  // Sales screens ask only for the currency.
  await read('/hub/business/v1/businesses/1', () =>
    encodeGetBusinessResponse({ business: { id: '1', name: 'Northwind', currency: 'USD' } })
  );
  await stubSales(read, crm);
  await stubCustomers(read, crm);
  await stubOutreach(read, crm);
  await stubNeighbours(read, crm);
  return crm;
}
