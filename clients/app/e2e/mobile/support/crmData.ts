import type { Campaign } from '@voxire/voxie/crm/campaign/v1/types';
import type { Customer } from '@voxire/voxie/crm/customer/v1/types';
import type { Feedback } from '@voxire/voxie/crm/feedback/v1/types';
import type {
  LoyaltyConfig,
  LoyaltyTier,
  LoyaltyTransaction,
} from '@voxire/voxie/crm/loyalty/v1/types';
import type {
  Activity,
  Contract,
  Deal,
  Lead,
  LeadImport,
  Pipeline,
  SalesTask,
} from '@voxire/voxie/crm/sales/v1/types';
import type { Segment } from '@voxire/voxie/crm/segment/v1/types';
import type { Settings } from '@voxire/voxie/crm/settings/v1/types';
import type { Template } from '@voxire/voxie/crm/template/v1/types';
import type { InvoiceSummary } from '@voxire/voxie/finance/invoices/v1/types';
import type { Customer as SupportCustomer } from '@voxire/voxie/support/customer/v1/types';
import { dayFrom, middayFrom } from './reads';
import type { MobileLanguage } from './session';

/** The clock the CRM stubs assume: a Wednesday, mid month. */
export const CRM_NOW = '2026-03-11T12:00:00Z';

// Ids are neither positions nor in order, so a screen that sends an index is caught.
/** The customer with the long name, points, a timeline, support tickets and an unpaid invoice. */
export const CRM_CUSTOMER_ID = '5127';
/** The newest lead: long company, long name, calls made and a task due today. */
export const CRM_LEAD_ID = '2417';
/** The open deal with the long title. */
export const CRM_DEAL_ID = '7302';
/** The won deal with a signed contract. */
export const CRM_WON_DEAL_ID = '7269';
/** The segment holding four of the customers. */
export const CRM_SEGMENT_ID = '643';
/** The email campaign that was sent. */
export const CRM_CAMPAIGN_ID = '836';
/** The email draft and the SMS draft, which the editors open with `?id=`. */
export const CRM_DRAFT_CAMPAIGN_IDS = { email: '829', sms: '847' };
/** The signed in user, who is also a rep. */
export const CRM_USER_ID = '1';

export const crmDay = (offset = 0): string => dayFrom(CRM_NOW, offset);
const stamp = (offset = 0): string => middayFrom(CRM_NOW, offset);
/** Sales times travel as unix seconds. `hour` is UTC, between 8 and 20 to stay on its day. */
const seconds = (offset = 0, hour = 12): string =>
  String(Date.parse(`${crmDay(offset)}T${String(hour).padStart(2, '0')}:00:00Z`) / 1000);
export const dayOf = (unixSeconds: string | undefined): string =>
  unixSeconds ? new Date(Number(unixSeconds) * 1000).toISOString().slice(0, 10) : '';

/** Kept in Latin letters in both languages, for mixed direction lines. */
const LATIN_NAME = ['Jonathan', 'Fairweather-Montgomery'] as const;
const LATIN_COMPANY = 'Fairweather & Montgomery Hospitality Ltd.';

const TEXT = {
  en: {
    reps: ['Karim Nassar', 'Maria-Christina Abou Ghazaleh-Papadopoulos'],
    customers: [
      ['Alexandra-Victoria', 'Konstantinopoulou Al-Mashhadani'],
      ['Rana', 'Haddad'],
      ['Omar', 'Khalil'],
      // Two scripts in one name, for the order they are drawn in.
      ['Nadia نادية', 'Saab'],
      ['Ziad', 'Mansour'],
    ],
    address: 'Port Road, Building 14, Karantina',
    cities: ['Beirut', 'Tripoli'],
    country: 'Lebanon',
    tags: ['Regular', 'Oat milk', 'Corporate orders'],
    customerNote: 'Prefers a call before noon.',
    timeline: [
      'Visited the Hamra branch',
      'Points added for a birthday',
      'Redeemed a free coffee',
      'Asked about catering for forty people in June',
    ],
    loyaltyNotes: ['Purchase', 'Free coffee', 'Birthday points'],
    rewards: [
      ['Free coffee', 'Any size, any day', 'Drinks'],
      ['Breakfast for two at the branch of your choice', 'Weekdays before eleven', 'Food'],
      ['Tote bag', 'Canvas, one size', 'Gifts'],
    ],
    tiers: [
      ['Bronze', 'Birthday drink'],
      ['Silver', 'Birthday drink', 'Free size upgrade'],
      ['Gold', 'Free size upgrade', 'Early access to new menus'],
      ['Platinum', 'Free delivery', 'A table held on weekends'],
    ],
    segments: [
      ['Gold members who spend more than two hundred and fifty', 'Best customers of the year'],
      ['New faces', 'Fewer than three visits'],
    ],
    campaigns: [
      'Spring menu announcement for our gold and platinum members',
      'Weekend offer',
      'Ramadan opening hours',
      'Loyalty points reminder',
    ],
    subject: 'The spring menu is here',
    body: 'Hello {{first_name}}, come and try the new spring menu.',
    sms: 'Two coffees for one this weekend.',
    templates: ['Welcome to the loyalty program', 'Points reminder', 'Old winter offer'],
    feedback: [
      'Great coffee and a warm welcome every single time we visit.',
      'The order took longer than expected.',
      'Lovely place to work from.',
    ],
    companies: [
      'Mediterranean Specialty Coffee Importers and Distribution',
      'Cedar Bakery',
      'Old Harbour Catering',
      'Green Terrace',
      'Northwind Offices',
      'Blue Door Hostel',
    ],
    people: [
      ['Maximiliano-Alexander', 'Abdulrahman Al-Shihabi'],
      ['Layla', 'Farah'],
      ['Samir', 'Khoury'],
      ['Dana', 'Azar'],
      ['Tarek', 'Salem'],
    ],
    jobs: ['Regional Procurement and Operations Manager', 'Owner'],
    industries: ['Food and beverage', 'Hospitality'],
    sources: ['Referral', 'Website', 'Trade fair'],
    disqualified: 'No budget this year',
    leadNote: 'Wants weekly deliveries to four branches.',
    activities: [
      'Asked for a price list and a sample box.',
      'Wants to meet next week.',
      'Sent the proposal with the updated prices.',
      'Walked through the offer with the owner.',
    ],
    tasks: [
      'Call back about the sample box and the delivery schedule for the four branches',
      'Send the price list',
      'Prepare the offer',
      'Visit the new branch',
      'Order business cards',
      'Confirm the tasting',
    ],
    pipelines: ['Sales', 'Partnerships'],
    stages: ['Qualified', 'Meeting', 'Proposal', 'Negotiation', 'Won', 'Lost'],
    partnerStages: ['Talking', 'Signed', 'Closed'],
    deals: [
      'Weekly coffee supply for all four branches with machine rental and barista training',
      'Office coffee corner',
      'Hostel breakfast',
      'Catering for the summer season',
      'Bakery espresso blend',
      'Terrace opening stock',
      'Meeting room refreshments',
      'Joint loyalty card',
    ],
    lost: 'Chose another supplier',
    plans: [
      'Espresso blend, two deliveries a month with machine maintenance included',
      'Opening stock',
      'Barista training',
    ],
  },
  ar: {
    reps: ['كريم نصار', 'ماريا كريستينا أبو غزالة بابادوبولوس'],
    customers: [
      ['عبد الرحمن نور الدين', 'الشهابي المقدسي الطرابلسي'],
      ['رنا', 'حداد'],
      ['عمر', 'خليل'],
      // Two scripts in one name, for the order they are drawn in.
      ['نادية Nadia', 'صعب'],
      ['زياد', 'منصور'],
    ],
    address: 'طريق المرفأ، مبنى 14، الكرنتينا',
    cities: ['بيروت', 'طرابلس'],
    country: 'لبنان',
    tags: ['زبون دائم', 'حليب الشوفان', 'طلبات الشركات'],
    customerNote: 'يفضّل الاتصال قبل الظهر.',
    timeline: [
      'زيارة إلى فرع الحمرا',
      'نقاط إضافية لعيد الميلاد',
      'استبدال قهوة مجانية',
      'سؤال عن تقديم الطعام لأربعين شخصًا في حزيران',
    ],
    loyaltyNotes: ['شراء', 'قهوة مجانية', 'نقاط عيد الميلاد'],
    rewards: [
      ['قهوة مجانية', 'أي حجم وفي أي يوم', 'مشروبات'],
      ['فطور لشخصين في الفرع الذي تختاره', 'أيام الأسبوع قبل الحادية عشرة', 'طعام'],
      ['حقيبة قماشية', 'مقاس واحد', 'هدايا'],
    ],
    tiers: [
      ['برونزي', 'مشروب عيد الميلاد'],
      ['فضي', 'مشروب عيد الميلاد', 'حجم أكبر مجانًا'],
      ['ذهبي', 'حجم أكبر مجانًا', 'تجربة القوائم الجديدة أولًا'],
      ['بلاتيني', 'توصيل مجاني', 'طاولة محجوزة في عطلة الأسبوع'],
    ],
    segments: [
      ['الأعضاء الذهبيون الذين ينفقون أكثر من مئتين وخمسين', 'أفضل عملاء السنة'],
      ['وجوه جديدة', 'أقل من ثلاث زيارات'],
    ],
    campaigns: [
      'إعلان قائمة الربيع لأعضاء المستويين الذهبي والبلاتيني',
      'عرض عطلة الأسبوع',
      'ساعات العمل في رمضان',
      'تذكير بنقاط الولاء',
    ],
    subject: 'وصلت قائمة الربيع',
    body: 'مرحبًا {{first_name}}، تفضّل بتجربة قائمة الربيع الجديدة.',
    sms: 'كوبان من القهوة بسعر واحد في عطلة الأسبوع.',
    templates: ['أهلًا بك في برنامج الولاء', 'تذكير بالنقاط', 'عرض الشتاء القديم'],
    feedback: [
      'قهوة رائعة واستقبال دافئ في كل زيارة لنا.',
      'استغرق الطلب وقتًا أطول من المتوقع.',
      'مكان جميل للعمل.',
    ],
    companies: [
      'الشركة المتوسطية لاستيراد القهوة المختصة وتوزيعها',
      'مخبز الأرز',
      'مطبخ المرفأ القديم',
      'الشرفة الخضراء',
      'مكاتب الشمال',
      'نزل الباب الأزرق',
    ],
    people: [
      ['عبد العزيز صلاح الدين', 'المهايني الدمشقي'],
      ['ليلى', 'فرح'],
      ['سمير', 'خوري'],
      ['دانا', 'عازار'],
      ['طارق', 'سالم'],
    ],
    jobs: ['مدير المشتريات والعمليات الإقليمي', 'المالك'],
    industries: ['أغذية ومشروبات', 'ضيافة'],
    sources: ['إحالة', 'الموقع الإلكتروني', 'معرض تجاري'],
    disqualified: 'لا ميزانية هذه السنة',
    leadNote: 'يريد توصيلًا أسبوعيًا إلى أربعة فروع.',
    activities: [
      'طلب لائحة أسعار وعلبة عينات.',
      'يريد اللقاء الأسبوع القادم.',
      'أُرسل العرض بالأسعار الجديدة.',
      'شرحنا العرض للمالك.',
    ],
    tasks: [
      'معاودة الاتصال بخصوص علبة العينات ومواعيد التوصيل إلى الفروع الأربعة',
      'إرسال لائحة الأسعار',
      'تحضير العرض',
      'زيارة الفرع الجديد',
      'طلب بطاقات العمل',
      'تأكيد موعد التذوق',
    ],
    pipelines: ['المبيعات', 'الشراكات'],
    stages: ['مؤهَّل', 'اجتماع', 'عرض', 'تفاوض', 'رابحة', 'خاسرة'],
    partnerStages: ['محادثات', 'موقَّعة', 'مغلقة'],
    deals: [
      'توريد القهوة أسبوعيًا إلى الفروع الأربعة مع استئجار الآلات وتدريب العاملين',
      'ركن القهوة في المكتب',
      'فطور النزل',
      'تقديم الطعام لموسم الصيف',
      'خلطة الإسبريسو للمخبز',
      'مخزون افتتاح الشرفة',
      'ضيافة غرف الاجتماعات',
      'بطاقة ولاء مشتركة',
    ],
    lost: 'اختار موردًا آخر',
    plans: [
      'خلطة الإسبريسو، توصيلتان في الشهر مع صيانة الآلات',
      'مخزون الافتتاح',
      'تدريب العاملين',
    ],
  },
} as const;

/** A number nobody holds: every one ends in `00 000` and three digits. */
const phone = (last: number): string => `+961 00 000 ${last}`;

export const fullName = (person: { firstName?: string; lastName?: string } | undefined): string =>
  [person?.firstName, person?.lastName].filter(Boolean).join(' ');

export const cents = (value: string | undefined): number => Math.round(Number(value ?? 0) * 100);
export const moneyText = (value: number): string => (value / 100).toFixed(2);
/** What a deal is worth in its first year: twelve months of a monthly value. */
export const firstYearCents = (deal: Deal): number =>
  cents(deal.value) * (deal.billing === 'monthly' ? 12 : 1);

const newestFirst = <T extends { id?: string; createdAt?: string }>(rows: T[]): T[] =>
  [...rows].sort((a, b) => {
    const [left, right] = [a.createdAt ?? '', b.createdAt ?? ''];
    if (left !== right) return left < right ? 1 : -1;
    return Number(b.id) - Number(a.id);
  });

// Customers and loyalty.

/** Newest first. Two share their creation time, one is inactive, one never visited. */
export function crmCustomers(language: MobileLanguage = 'en'): Customer[] {
  const { customers, address, cities, country, tags, customerNote } = TEXT[language];
  const base: Customer = {
    ownerId: CRM_USER_ID,
    country,
    city: cities[0],
    notes: '',
    tags: [],
    consent: { marketing: true },
    isActive: true,
    updatedAt: stamp(-2),
  };
  return newestFirst([
    {
      ...base,
      id: CRM_CUSTOMER_ID,
      firstName: customers[0][0],
      lastName: customers[0][1],
      email: 'alexandra.victoria.konstantinopoulou@customers.example',
      phone: phone(101),
      dateOfBirth: '1988-06-02',
      gender: 'female',
      address,
      loyaltyPoints: '1840',
      totalSpent: 2310.5,
      visitCount: '46',
      lastVisitAt: stamp(-1),
      loyaltyTier: 'gold',
      tags: [...tags],
      notes: customerNote,
      createdAt: stamp(-4),
    },
    {
      ...base,
      id: '5093',
      firstName: customers[1][0],
      lastName: customers[1][1],
      email: 'rana@customers.example',
      phone: phone(102),
      loyaltyPoints: '620',
      totalSpent: 745,
      visitCount: '15',
      lastVisitAt: stamp(-3),
      loyaltyTier: 'silver',
      tags: [tags[0]],
      createdAt: stamp(-9),
    },
    {
      ...base,
      id: '5118',
      firstName: LATIN_NAME[0],
      lastName: LATIN_NAME[1],
      email: 'jonathan@customers.example',
      phone: phone(103),
      loyaltyPoints: '5260',
      totalSpent: 6120.75,
      visitCount: '88',
      lastVisitAt: stamp(-2),
      loyaltyTier: 'platinum',
      tags: [tags[2]],
      createdAt: stamp(-40),
    },
    {
      ...base,
      id: '5141',
      firstName: customers[2][0],
      lastName: customers[2][1],
      email: 'omar@customers.example',
      phone: phone(104),
      city: cities[1],
      loyaltyPoints: '1510',
      totalSpent: 1204,
      visitCount: '31',
      lastVisitAt: stamp(-12),
      loyaltyTier: 'gold',
      consent: { marketing: false },
      createdAt: stamp(-40),
    },
    {
      ...base,
      id: '5076',
      firstName: customers[3][0],
      lastName: customers[3][1],
      email: 'nadia@customers.example',
      phone: phone(105),
      loyaltyPoints: '0',
      totalSpent: 0,
      visitCount: '0',
      loyaltyTier: 'bronze',
      createdAt: stamp(-61),
    },
    {
      ...base,
      id: '5104',
      firstName: customers[4][0],
      lastName: customers[4][1],
      email: 'ziad@customers.example',
      phone: phone(106),
      loyaltyPoints: '90',
      totalSpent: 38.5,
      visitCount: '2',
      lastVisitAt: stamp(-75),
      loyaltyTier: 'bronze',
      isActive: false,
      createdAt: stamp(-120),
    },
  ]);
}

export interface CrmTimelineEntry {
  id: string;
  customerId: string;
  type: 'visit' | 'award' | 'reward' | 'note';
  description: string;
  createdAt: string;
}

/** Newest first. Only the customer with the long name has any. */
export function crmTimeline(language: MobileLanguage = 'en'): CrmTimelineEntry[] {
  const [visit, award, reward, note] = TEXT[language].timeline;
  const entry = (
    id: string,
    type: CrmTimelineEntry['type'],
    description: string,
    day: number
  ): CrmTimelineEntry => ({
    id,
    customerId: CRM_CUSTOMER_ID,
    type,
    description,
    createdAt: stamp(day),
  });
  return newestFirst([
    entry('9462', 'visit', visit, -1),
    entry('9427', 'note', note, -2),
    entry('9441', 'reward', reward, -2),
    entry('9418', 'award', award, -4),
  ]);
}

/** Newest first. The balances add up to the points on the customers. */
export function crmTransactions(language: MobileLanguage = 'en'): LoyaltyTransaction[] {
  const [purchase, redeemed, birthday] = TEXT[language].loyaltyNotes;
  const row = (
    id: string,
    customerId: string,
    type: string,
    before: number,
    after: number,
    description: string,
    day: number
  ): LoyaltyTransaction => ({
    id,
    ownerId: CRM_USER_ID,
    customerId,
    type,
    points: String(after - before),
    balanceBefore: String(before),
    balanceAfter: String(after),
    description,
    createdAt: stamp(day),
  });
  return newestFirst([
    row('6713', CRM_CUSTOMER_ID, 'earn', 1800, 1840, purchase, -1),
    row('6694', CRM_CUSTOMER_ID, 'redeem', 1950, 1800, redeemed, -2),
    row('6728', '5093', 'earn', 600, 620, purchase, -3),
    row('6681', CRM_CUSTOMER_ID, 'award', 1850, 1950, birthday, -4),
  ]);
}

/** The thresholds and rates the server answers for a business that saved none. */
export function crmLoyaltyConfig(overrides: Partial<LoyaltyConfig> = {}): LoyaltyConfig {
  return {
    id: '7',
    ownerId: CRM_USER_ID,
    isEnabled: true,
    pointsPerCurrencyUnit: 1,
    currencyPerPoint: 0.01,
    bronzeMin: '0',
    silverMin: '500',
    goldMin: '1500',
    platinumMin: '5000',
    bronzeDiscountPct: 0,
    silverDiscountPct: 5,
    goldDiscountPct: 10,
    platinumDiscountPct: 15,
    pointsExpiryDays: '365',
    updatedAt: stamp(-30),
    ...overrides,
  };
}

/** In their saved order. */
export function crmTiers(language: MobileLanguage = 'en'): LoyaltyTier[] {
  const ids = ['94', '87', '91', '89'];
  const points = ['0', '500', '1500', '5000'];
  return TEXT[language].tiers.map(([name, ...perks], index) => ({
    id: ids[index],
    ownerId: CRM_USER_ID,
    name,
    minPoints: points[index],
    discountPct: index * 5,
    perks: JSON.stringify(perks),
    sortOrder: String(index + 1),
    createdAt: stamp(-90),
    updatedAt: stamp(-30),
  }));
}

export interface CrmReward {
  id: number;
  name: string;
  description: string;
  category: string;
  points_cost: number;
  /** `null` is unlimited. */
  stock: number | null;
  icon: string;
  active: boolean;
}

/** Cheapest first. The last one is switched off. */
export function crmRewards(language: MobileLanguage = 'en'): CrmReward[] {
  const [coffee, breakfast, bag] = TEXT[language].rewards;
  const reward = (
    id: number,
    [name, description, category]: readonly [string, string, string],
    points_cost: number,
    stock: number | null,
    active = true
  ): CrmReward => ({ id, name, description, category, points_cost, stock, icon: '', active });
  return [
    reward(478, coffee, 150, null),
    reward(461, breakfast, 1200, 12),
    reward(469, bag, 2000, 0, false),
  ];
}

export function crmSegments(language: MobileLanguage = 'en'): Segment[] {
  const [gold, fresh] = TEXT[language].segments;
  const segment = (
    id: string,
    [name, description]: readonly [string, string],
    rules: string[],
    day: number
  ): Segment => ({
    id,
    ownerId: CRM_USER_ID,
    name,
    description,
    filters: JSON.stringify({ rules }),
    createdAt: stamp(day),
    updatedAt: stamp(day),
  });
  return newestFirst([
    segment(CRM_SEGMENT_ID, gold, ['totalSpent > 250', 'loyaltyPoints > 500'], -6),
    segment('658', fresh, ['visits < 3'], -20),
  ]);
}

// Campaigns, templates, feedback and settings.

/**
 * Newest first: a sent email, two drafts and a scheduled text message. The email went to
 * three of the four people in its segment, because one of them takes no marketing.
 */
export function crmCampaigns(language: MobileLanguage = 'en'): Campaign[] {
  const { campaigns, subject, body, sms } = TEXT[language];
  const base: Campaign = { ownerId: CRM_USER_ID, updatedAt: stamp(-1) };
  return newestFirst([
    {
      ...base,
      id: CRM_CAMPAIGN_ID,
      name: campaigns[0],
      channel: 'email',
      status: 'sent',
      segmentId: CRM_SEGMENT_ID,
      subject,
      content: body,
      sentAt: stamp(-2),
      audienceCount: '4',
      sentCount: '3',
      deliveredCount: '3',
      openedCount: '2',
      clickedCount: '1',
      createdAt: stamp(-5),
    },
    {
      ...base,
      id: CRM_DRAFT_CAMPAIGN_IDS.sms,
      name: campaigns[1],
      channel: 'sms',
      status: 'draft',
      segmentId: CRM_SEGMENT_ID,
      content: sms,
      createdAt: stamp(-7),
    },
    {
      ...base,
      id: CRM_DRAFT_CAMPAIGN_IDS.email,
      name: campaigns[2],
      channel: 'email',
      status: 'draft',
      segmentId: '658',
      subject,
      content: body,
      createdAt: stamp(-7),
    },
    {
      ...base,
      id: '815',
      name: campaigns[3],
      channel: 'sms',
      status: 'scheduled',
      segmentId: CRM_SEGMENT_ID,
      content: sms,
      scheduledAt: stamp(4),
      createdAt: stamp(-15),
    },
  ]);
}

/** Newest first, the inactive one included. */
export function crmTemplates(language: MobileLanguage = 'en'): Template[] {
  const { templates, subject, body, sms } = TEXT[language];
  const base: Template = {
    ownerId: CRM_USER_ID,
    variables: JSON.stringify(['first_name']),
    isActive: true,
    updatedAt: stamp(-8),
  };
  return newestFirst([
    {
      ...base,
      id: '362',
      name: templates[0],
      type: 'email',
      subject,
      body,
      createdAt: stamp(-10),
    },
    { ...base, id: '374', name: templates[1], type: 'sms', body: sms, createdAt: stamp(-25) },
    {
      ...base,
      id: '351',
      name: templates[2],
      type: 'email',
      subject,
      body,
      isActive: false,
      createdAt: stamp(-95),
    },
  ]);
}

/** Newest first: a promoter, a review and a detractor. */
export function crmFeedback(language: MobileLanguage = 'en'): Feedback[] {
  const [praise, slow, place] = TEXT[language].feedback;
  const names = new Map(crmCustomers(language).map((row) => [row.id, fullName(row)]));
  const row = (
    id: string,
    customerId: string,
    type: 'nps' | 'review',
    score: number,
    comment: string,
    source: string,
    day: number
  ): Feedback => ({
    id,
    ownerId: CRM_USER_ID,
    customerId,
    customerName: names.get(customerId),
    type,
    score,
    comment,
    source,
    createdAt: stamp(day),
  });
  return newestFirst([
    row('1284', CRM_CUSTOMER_ID, 'nps', 10, praise, 'survey', -1),
    row('1262', '5118', 'review', 4, place, 'app', -3),
    row('1297', '5093', 'nps', 5, slow, 'pos', -3),
  ]);
}

export function crmSettings(overrides: Partial<Settings> = {}): Settings {
  return {
    id: '7',
    ownerId: CRM_USER_ID,
    defaultConsent: true,
    fromEmail: 'hello@northwind.example',
    fromName: 'Northwind',
    smsSenderId: 'NORTHWIND',
    timezone: 'Asia/Beirut',
    createdAt: stamp(-200),
    updatedAt: stamp(-30),
    ...overrides,
  };
}

// Sales.

export interface CrmRep {
  id: string;
  name: string;
}

/** By name, like the server. The signed in user is one of them. */
export function crmReps(language: MobileLanguage = 'en'): CrmRep[] {
  const [karim, maria] = TEXT[language].reps;
  return [
    { id: CRM_USER_ID, name: 'Sam Test' },
    { id: '27', name: karim },
    { id: '14', name: maria },
  ].sort((a, b) => a.name.localeCompare(b.name, language));
}

/** Two pipelines. The first is the default one, with the stages the server starts with. */
export function crmPipelines(language: MobileLanguage = 'en'): Pipeline[] {
  const { pipelines, stages, partnerStages } = TEXT[language];
  const build = (
    id: string,
    name: string,
    isDefault: boolean,
    rows: [id: string, name: string, probability: number, kind?: 'won' | 'lost'][]
  ): Pipeline => ({
    id,
    name,
    isDefault,
    stages: rows.map(([stageId, stageName, probability, kind], position) => ({
      id: stageId,
      pipelineId: id,
      name: stageName,
      position,
      probability,
      kind: kind ?? 'open',
    })),
  });
  return [
    build('38', pipelines[0], true, [
      ['157', stages[0], 10],
      ['152', stages[1], 25],
      ['164', stages[2], 50],
      ['159', stages[3], 75],
      ['171', stages[4], 100, 'won'],
      ['168', stages[5], 0, 'lost'],
    ]),
    build('31', pipelines[1], false, [
      ['183', partnerStages[0], 40],
      ['188', partnerStages[1], 100, 'won'],
      ['181', partnerStages[2], 0, 'lost'],
    ]),
  ];
}

/** Newest first: calls, a message, a meeting and a change of stage. */
export function crmActivities(language: MobileLanguage = 'en'): Activity[] {
  const { activities, stages } = TEXT[language];
  return [
    {
      id: '3318',
      leadId: CRM_LEAD_ID,
      type: 'call',
      outcome: 'callback',
      notes: activities[0],
      durationSeconds: 245,
      createdBy: CRM_USER_ID,
      occurredAt: seconds(0, 9),
    },
    {
      id: '3352',
      leadId: '2466',
      type: 'call',
      outcome: 'connected',
      notes: activities[1],
      durationSeconds: 130,
      createdBy: '27',
      occurredAt: seconds(-1),
    },
    {
      id: '3341',
      dealId: CRM_DEAL_ID,
      type: 'email',
      notes: activities[2],
      createdBy: CRM_USER_ID,
      occurredAt: seconds(-1),
    },
    {
      id: '3307',
      leadId: CRM_LEAD_ID,
      type: 'call',
      outcome: 'no_answer',
      durationSeconds: 0,
      createdBy: CRM_USER_ID,
      occurredAt: seconds(-2),
    },
    {
      id: '3329',
      dealId: CRM_DEAL_ID,
      type: 'stage_change',
      fromStage: stages[0],
      toStage: stages[2],
      createdBy: CRM_USER_ID,
      occurredAt: seconds(-3),
    },
    {
      id: '3296',
      leadId: '2455',
      type: 'meeting',
      notes: activities[3],
      durationSeconds: 1800,
      createdBy: '27',
      occurredAt: seconds(-6),
    },
    {
      id: '3283',
      leadId: '2378',
      type: 'call',
      outcome: 'not_interested',
      durationSeconds: 60,
      createdBy: '14',
      occurredAt: seconds(-16),
    },
  ];
}

/** Two overdue, two due today, two later and one done. The answer adds who each is about. */
export function crmTasks(language: MobileLanguage = 'en'): SalesTask[] {
  const { tasks } = TEXT[language];
  return [
    {
      id: '4419',
      dealId: '7341',
      title: tasks[1],
      type: 'email',
      dueDate: crmDay(-3),
      assignedTo: '27',
      createdAt: seconds(-8),
    },
    {
      id: '4436',
      leadId: '2466',
      title: tasks[5],
      type: 'call',
      dueDate: crmDay(-1),
      assignedTo: CRM_USER_ID,
      createdAt: seconds(-1),
    },
    {
      id: '4402',
      leadId: CRM_LEAD_ID,
      title: tasks[0],
      type: 'call',
      dueDate: crmDay(),
      assignedTo: CRM_USER_ID,
      createdAt: seconds(-2),
    },
    {
      id: '4427',
      dealId: CRM_DEAL_ID,
      title: tasks[2],
      type: 'todo',
      dueDate: crmDay(),
      assignedTo: CRM_USER_ID,
      createdAt: seconds(-3),
    },
    {
      id: '4458',
      leadId: '2402',
      title: tasks[3],
      type: 'meeting',
      dueDate: crmDay(5),
      createdAt: seconds(-4),
    },
    {
      id: '4445',
      title: tasks[4],
      type: 'todo',
      dueDate: crmDay(9),
      assignedTo: CRM_USER_ID,
      createdAt: seconds(-4),
    },
    {
      id: '4391',
      leadId: CRM_LEAD_ID,
      title: tasks[1],
      type: 'email',
      dueDate: crmDay(-2),
      assignedTo: CRM_USER_ID,
      completedAt: seconds(-2),
      createdAt: seconds(-3),
    },
  ];
}

/** The last activity and the next open task, which the server keeps on the lead or deal. */
function worked(
  key: 'leadId' | 'dealId',
  id: string | undefined,
  activities: Activity[],
  tasks: SalesTask[]
): { calls: number; lastActivityAt?: string; nextFollowUp?: string } {
  const own = activities.filter((row) => row[key] === id && row.type !== 'stage_change');
  const times = own.map((row) => Number(row.occurredAt));
  const due = tasks
    .filter((row) => row[key] === id && !row.completedAt)
    .map((row) => row.dueDate ?? '')
    .sort();
  return {
    calls: own.filter((row) => row.type === 'call').length,
    ...(times.length > 0 && { lastActivityAt: String(Math.max(...times)) }),
    ...(due.length > 0 && { nextFollowUp: due[0] }),
  };
}

/** One lead in each status, one with only a company, and two created at the same time. */
export function crmLeads(
  language: MobileLanguage = 'en',
  activities: Activity[] = crmActivities(language),
  tasks: SalesTask[] = crmTasks(language)
): Lead[] {
  const { companies, people, jobs, industries, sources, cities, country, disqualified, leadNote } =
    TEXT[language];
  const person = (index: number): Lead => ({
    firstName: people[index][0],
    lastName: people[index][1],
  });
  const base: Lead = {
    status: 'new',
    country,
    city: cities[0],
    billing: 'monthly',
    updatedAt: seconds(-1),
  };
  const rows: Lead[] = [
    {
      ...base,
      ...person(0),
      id: CRM_LEAD_ID,
      companyName: companies[0],
      jobTitle: jobs[0],
      email: 'purchasing.department@mediterranean-coffee-importers.example',
      phone: phone(201),
      website: 'https://mediterranean-coffee-importers.example',
      linkedin: 'https://linkedin.example/in/purchasing',
      industry: industries[0],
      size: '51-200',
      source: sources[0],
      status: 'attempting',
      assignedTo: CRM_USER_ID,
      value: '1250.00',
      notes: leadNote,
      createdAt: seconds(-2),
    },
    {
      ...base,
      ...person(1),
      id: '2391',
      companyName: companies[1],
      jobTitle: jobs[1],
      email: 'layla@cedar-bakery.example',
      phone: phone(202),
      industry: industries[0],
      size: '1-10',
      source: sources[1],
      assignedTo: '14',
      value: '320.00',
      createdAt: seconds(-3),
    },
    {
      ...base,
      firstName: LATIN_NAME[0],
      lastName: LATIN_NAME[1],
      id: '2448',
      companyName: LATIN_COMPANY,
      jobTitle: jobs[1],
      email: 'office@fairweather.example',
      phone: phone(203),
      industry: industries[1],
      source: sources[2],
      billing: 'one_time',
      value: '4800.00',
      createdAt: seconds(-3),
    },
    {
      ...base,
      ...person(2),
      id: '2466',
      companyName: companies[2],
      email: 'samir@old-harbour.example',
      phone: phone(204),
      industry: industries[1],
      source: sources[0],
      status: 'connected',
      assignedTo: CRM_USER_ID,
      createdAt: seconds(-5),
    },
    {
      ...base,
      id: '2433',
      companyName: companies[4],
      source: sources[1],
      createdAt: seconds(-7),
    },
    {
      ...base,
      ...person(3),
      id: '2402',
      companyName: companies[3],
      email: 'dana@green-terrace.example',
      phone: phone(205),
      city: cities[1],
      industry: industries[1],
      source: sources[2],
      status: 'nurture',
      createdAt: seconds(-12),
    },
    {
      ...base,
      ...person(4),
      id: '2455',
      companyName: companies[5],
      email: 'tarek@blue-door.example',
      phone: phone(206),
      industry: industries[1],
      source: sources[0],
      status: 'qualified',
      assignedTo: '27',
      billing: 'one_time',
      value: '900.00',
      dealId: '7288',
      convertedAt: seconds(-5),
      createdAt: seconds(-14),
    },
    {
      ...base,
      ...person(1),
      id: '2378',
      source: sources[1],
      phone: phone(207),
      status: 'disqualified',
      disqualifyReason: disqualified,
      assignedTo: '14',
      createdAt: seconds(-18),
    },
  ];
  return newestFirst(
    rows.map((row) => {
      const { calls, ...work } = worked('leadId', row.id, activities, tasks);
      return { ...row, ...work, attemptCount: calls };
    })
  );
}

/** Newest first: four open, two won, one lost, and one in the second pipeline. */
export function crmDeals(
  language: MobileLanguage = 'en',
  activities: Activity[] = crmActivities(language),
  tasks: SalesTask[] = crmTasks(language)
): Deal[] {
  const { deals, companies, people, customers, sources, lost } = TEXT[language];
  const base: Deal = { pipelineId: '38', status: 'open', billing: 'monthly', source: sources[0] };
  const name = ([first, last]: readonly [string, string]): string => `${first} ${last}`;
  const rows: Deal[] = [
    {
      ...base,
      id: CRM_DEAL_ID,
      stageId: '164',
      title: deals[0],
      customerId: CRM_CUSTOMER_ID,
      contactName: name(customers[0]),
      companyName: companies[0],
      value: '1250.00',
      expectedCloseDate: crmDay(12),
      assignedTo: CRM_USER_ID,
      stageChangedAt: seconds(-3),
      createdAt: seconds(-4),
    },
    {
      ...base,
      id: '7288',
      stageId: '157',
      title: deals[2],
      leadId: '2455',
      contactName: name(people[4]),
      companyName: companies[5],
      value: '900.00',
      billing: 'one_time',
      expectedCloseDate: crmDay(30),
      assignedTo: '27',
      stageChangedAt: seconds(-5),
      createdAt: seconds(-5),
    },
    {
      ...base,
      id: '7341',
      stageId: '157',
      title: deals[1],
      contactName: name(people[2]),
      companyName: companies[4],
      value: '3600.00',
      billing: 'yearly',
      expectedCloseDate: crmDay(-2),
      assignedTo: '27',
      stageChangedAt: seconds(-9),
      createdAt: seconds(-9),
    },
    {
      ...base,
      id: '7315',
      stageId: '159',
      title: deals[3],
      contactName: name(LATIN_NAME),
      companyName: LATIN_COMPANY,
      value: '8400.00',
      billing: 'one_time',
      stageChangedAt: seconds(-2),
      createdAt: seconds(-16),
    },
    {
      ...base,
      id: '7327',
      pipelineId: '31',
      stageId: '183',
      title: deals[7],
      companyName: companies[3],
      value: '2000.00',
      billing: 'yearly',
      assignedTo: CRM_USER_ID,
      stageChangedAt: seconds(-20),
      createdAt: seconds(-20),
    },
    {
      ...base,
      id: CRM_WON_DEAL_ID,
      stageId: '171',
      title: deals[4],
      customerId: '5093',
      contactName: name(customers[1]),
      companyName: companies[1],
      value: '240.00',
      assignedTo: CRM_USER_ID,
      status: 'won',
      closedAt: seconds(-3),
      stageChangedAt: seconds(-3),
      createdAt: seconds(-24),
    },
    {
      ...base,
      id: '7296',
      stageId: '168',
      title: deals[6],
      companyName: companies[4],
      value: '1500.00',
      billing: 'one_time',
      assignedTo: '14',
      status: 'lost',
      lostReason: lost,
      closedAt: seconds(-6),
      stageChangedAt: seconds(-6),
      createdAt: seconds(-33),
    },
    {
      ...base,
      id: '7254',
      stageId: '171',
      title: deals[5],
      customerId: '5118',
      contactName: name(LATIN_NAME),
      companyName: companies[3],
      value: '5000.00',
      billing: 'one_time',
      assignedTo: '27',
      status: 'won',
      closedAt: seconds(-40),
      stageChangedAt: seconds(-40),
      createdAt: seconds(-70),
    },
  ];
  return newestFirst(
    rows.map((row) => {
      const { lastActivityAt, nextFollowUp } = worked('dealId', row.id, activities, tasks);
      return {
        ...row,
        amount: moneyText(firstYearCents(row)),
        ...(lastActivityAt && { lastActivityAt }),
        ...(nextFollowUp && { nextFollowUp }),
      };
    })
  );
}

/** Newest first: a signed one, a draft, and one signed without a deal. */
export function crmContracts(language: MobileLanguage = 'en'): Contract[] {
  const { plans, customers } = TEXT[language];
  return newestFirst([
    {
      id: '926',
      dealId: CRM_WON_DEAL_ID,
      customerId: '5093',
      plan: plans[0],
      value: '240.00',
      billing: 'monthly',
      seats: 2,
      startDate: crmDay(-3),
      endDate: crmDay(362),
      signedAt: crmDay(-3),
      signedByName: `${customers[1][0]} ${customers[1][1]}`,
      createdAt: seconds(-3),
      updatedAt: seconds(-3),
    },
    {
      id: '911',
      dealId: '7254',
      customerId: '5118',
      plan: plans[1],
      value: '5000.00',
      billing: 'one_time',
      createdAt: seconds(-40),
      updatedAt: seconds(-40),
    },
    {
      id: '918',
      plan: plans[2],
      value: '650.00',
      billing: 'one_time',
      startDate: crmDay(-60),
      signedAt: crmDay(-62),
      signedByName: `${LATIN_NAME[0]} ${LATIN_NAME[1]}`,
      createdAt: seconds(-62),
      updatedAt: seconds(-62),
    },
  ]);
}

export function crmLeadImports(): LeadImport[] {
  return [
    {
      id: '73',
      fileName: 'trade-fair-visitors-spring-2026-beirut-exhibition-centre.csv',
      totalRows: 48,
      created: 41,
      updated: 4,
      skipped: 2,
      failed: 1,
      status: 'completed',
      createdBy: CRM_USER_ID,
      createdAt: seconds(-7),
      completedAt: seconds(-7),
    },
  ];
}

// What the customer profile reads from Support and Finance.

export function crmSupportCustomers(language: MobileLanguage = 'en'): SupportCustomer[] {
  const customer = crmCustomers(language).find((row) => row.id === CRM_CUSTOMER_ID);
  return [
    {
      id: '217',
      businessId: '1',
      name: fullName(customer),
      email: customer?.email,
      phone: customer?.phone,
      customerId: CRM_CUSTOMER_ID,
      totalTickets: 3,
      lastTicketAt: stamp(-5),
      createdAt: stamp(-50),
    },
  ];
}

/** An invoice and the customer it is billed to, which the summary itself leaves out. */
export interface CrmInvoice {
  customerId: string;
  invoice: InvoiceSummary;
}

/** Newest first: one part paid, one paid. */
export function crmInvoices(language: MobileLanguage = 'en'): CrmInvoice[] {
  const clientName = fullName(crmCustomers(language).find((row) => row.id === CRM_CUSTOMER_ID));
  const base: InvoiceSummary = { clientName, currency: 'USD' };
  return [
    {
      customerId: CRM_CUSTOMER_ID,
      invoice: {
        ...base,
        id: '1172',
        invoiceNumber: 'INV-0042',
        status: 'sent',
        issueDate: crmDay(-10),
        dueDate: crmDay(20),
        total: 480.5,
        amountPaid: 100,
        amountDue: 380.5,
        createdAt: stamp(-10),
      },
    },
    {
      customerId: CRM_CUSTOMER_ID,
      invoice: {
        ...base,
        id: '1158',
        invoiceNumber: 'INV-0037',
        status: 'paid',
        issueDate: crmDay(-45),
        dueDate: crmDay(-15),
        paidDate: crmDay(-20),
        total: 220,
        amountPaid: 220,
        amountDue: 0,
        createdAt: stamp(-45),
      },
    },
  ];
}
