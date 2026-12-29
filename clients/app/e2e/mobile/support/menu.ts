import type { MenuLayoutConfig } from '@voxire/menu';
import { encodeListCategoriesResponse, type Category } from '@voxire/voxie/erp/category/v1/types';
import { encodeLookupBusinessBySlugResponse } from '@voxire/voxie/hub/business/v1/types';
import {
  encodeGetConfigResponse,
  encodeGetCustomDomainResponse,
} from '@voxire/voxie/hub/config/v1/types';
import {
  encodeGetMenuAnalyticsSummaryResponse,
  encodeGetMenuProfileResponse,
  encodeListBranchMenuItemsResponse,
  encodeListMenuBannersResponse,
  encodeListMenuCurrenciesResponse,
  encodeListMenuPresetsResponse,
  encodeListMenuReviewsResponse,
  encodeListMenuTranslationsResponse,
  encodeListStampCardsResponse,
  encodeListTableActionsResponse,
  type BranchMenuItemConfig,
  type GetMenuAnalyticsSummaryResponse,
  type MenuBanner,
  type MenuCurrency,
  type MenuPreset,
  type MenuProfile,
  type MenuReview,
  type MenuStampCard,
} from '@voxire/voxie/hub/menu/v1/types';
import { encodeListLocationsResponse, type Location } from '@voxire/voxie/pos/location/v1/types';
import { encodeListMenuItemsResponse, type MenuItem } from '@voxire/voxie/pos/menu_item/v1/types';
import { encodeListTablesResponse, type Table } from '@voxire/voxie/pos/table/v1/types';
import type { BrowserContext, Page } from '../../fixtures';
import { byOffset, inStatus, middayFrom, stubRead, type ReadAnswer } from './reads';
import { PORTAL_URL, stubMobileSession, type MobileLanguage } from './session';

/** The clock the Menus stubs assume: a Wednesday, mid month. */
export const MENU_NOW = '2026-03-11T12:00:00Z';

/** The item with the long name and SKU. Open it with `/create-item?itemId=`. */
export const MENU_LONG_ITEM_ID = '2417';
/** Pending, preparing and completed, newest first. The first has two lines and a long customer. */
export const MENU_ORDER_IDS = [9374, 9351, 9338];
export const MENU_BRANCH_IDS = ['63', '58'];
const BRANCH_SLUGS: Record<string, string> = { '63': 'karantina', '58': 'hamra' };
export const MENU_SLUG = 'northwind';

export const menuUrl = (path: string): string => `${PORTAL_URL}${path}`;

const stamp = (offset = 0): string => middayFrom(MENU_NOW, offset);
const money = (value: number): number => Math.round(value * 100) / 100;

const TEXT = {
  en: {
    business: 'Northwind',
    branches: ['Karantina Roastery and Coffee House', 'Hamra'],
    addresses: ['Port Road, Building 14, Karantina, Beirut', 'Hamra Street, Beirut'],
    categories: [
      'Espresso drinks',
      'Filter coffee',
      'Iced coffee',
      'Tea and infusions',
      'Fresh juices',
      'Smoothies',
      'Breakfast plates',
      'Sandwiches',
      'Salads',
      'Pastries',
      'Cakes by the slice',
      'Whole cakes to order',
      'Gluten free',
      'Coffee beans',
      'Gift sets',
    ],
    items: [
      'Iced spanish latte with house made salted caramel and oat milk',
      'Flat white',
      'Pistachio croissant',
    ],
    itemNote: 'Double shot, sweetened condensed milk, served over ice.',
    customers: [
      'Alexandra Papadopoulos Montgomery of Harbour View Residences',
      'Karim Nassar',
      'Rana Haddad',
    ],
    orderNote: 'Please ring the second bell.',
    bannerTitle: 'Free pastry with every large filter coffee until eleven a.m.',
    bannerBody: 'Every weekday, dine in and pickup, while stocks last.',
    stampTitle: 'Ten coffees card',
    stampReward: 'A free large coffee',
    story: 'A small roastery by the port, roasting every Tuesday since 2014.',
    hours: 'Monday to Saturday, 7:00 to 19:00',
    preset: 'Evening menu',
    reviews: [
      ['Maya Khoury', 'The best flat white in the city, and the staff remember your order.'],
      ['Omar Farhat', 'Good coffee, but the queue was long on Saturday morning.'],
      ['Lea Saad', 'Cold croissant.'],
    ],
    tables: ['Terrace 1', 'Window 4', 'Bar'],
  },
  ar: {
    business: 'رياح الشمال',
    branches: ['محمصة ومقهى الكرنتينا', 'الحمرا'],
    addresses: ['طريق المرفأ، مبنى 14، الكرنتينا، بيروت', 'شارع الحمرا، بيروت'],
    categories: [
      'مشروبات الإسبريسو',
      'قهوة مفلترة',
      'قهوة مثلجة',
      'شاي وأعشاب',
      'عصائر طازجة',
      'سموذي',
      'أطباق الفطور',
      'سندويشات',
      'سلطات',
      'معجنات',
      'قطع الحلوى',
      'قوالب حلوى عند الطلب',
      'خالٍ من الغلوتين',
      'حبوب القهوة',
      'علب هدايا',
    ],
    items: [
      'لاتيه إسباني مثلج بالكراميل المملح المحضر في المحل وحليب الشوفان',
      'فلات وايت',
      'كرواسون بالفستق',
    ],
    itemNote: 'جرعة مضاعفة وحليب مكثف محلى، يقدم مع الثلج.',
    customers: ['ألكسندرا بابادوبولوس مونتغمري من سكن إطلالة المرفأ', 'كريم نصار', 'رنا حداد'],
    orderNote: 'يرجى قرع الجرس الثاني.',
    bannerTitle: 'قطعة معجنات مجانية مع كل قهوة مفلترة كبيرة حتى الحادية عشرة',
    bannerBody: 'كل أيام الأسبوع، في المحل أو للاستلام، حتى نفاد الكمية.',
    stampTitle: 'بطاقة عشر قهوات',
    stampReward: 'قهوة كبيرة مجانية',
    story: 'محمصة صغيرة قرب المرفأ تحمّص كل ثلاثاء منذ 2014.',
    hours: 'الاثنين إلى السبت، 7:00 حتى 19:00',
    preset: 'قائمة المساء',
    reviews: [
      ['مايا خوري', 'أفضل فلات وايت في المدينة، والموظفون يتذكرون طلبك.'],
      ['عمر فرحات', 'قهوة جيدة لكن الانتظار طال صباح السبت.'],
      ['ليا سعد', 'الكرواسون كان باردًا.'],
    ],
    tables: ['الشرفة 1', 'النافذة 4', 'البار'],
  },
} as const;

/** One row of `GET /pos/orders`, which has no TypeSpec contract: ids are numbers on the wire. */
export interface MenuOrder {
  id: number;
  status: string;
  payment_status?: string;
  customer_name: string;
  subtotal: number;
  discount_amount: number;
  tax_amount: number;
  total: number;
  notes: string;
  created_at: string;
  updated_at: string;
  items: MenuOrderItem[];
}

export interface MenuOrderItem {
  id: number;
  order_id: number;
  menu_item_id: number;
  name: string;
  sku: string;
  quantity: number;
  unit_price: number;
  total: number;
}

type OrderLine = [menuItemId: number, name: string, quantity: number, unitPrice: number];

/** Builds an order whose subtotal is the sum of its lines, taxed at 11%. */
export function menuOrder(
  id: number,
  lines: OrderLine[],
  overrides: Partial<MenuOrder> = {}
): MenuOrder {
  const items = lines.map(([menuItemId, name, quantity, unitPrice], index) => ({
    id: id * 10 + index + 3,
    order_id: id,
    menu_item_id: menuItemId,
    name,
    sku: '',
    quantity,
    unit_price: unitPrice,
    total: money(quantity * unitPrice),
  }));
  const subtotal = money(items.reduce((sum, item) => sum + item.total, 0));
  const tax = money(subtotal * 0.11);
  return {
    id,
    status: 'pending',
    customer_name: '',
    subtotal,
    discount_amount: 0,
    tax_amount: tax,
    total: money(subtotal + tax),
    notes: '',
    created_at: stamp(),
    updated_at: stamp(),
    items,
    ...overrides,
  };
}

export function menuOrders(language: MobileLanguage = 'en'): MenuOrder[] {
  const { items, customers, orderNote } = TEXT[language];
  const at = (time: string) => ({
    created_at: `2026-03-11T${time}:00Z`,
    updated_at: `2026-03-11T${time}:00Z`,
  });
  return [
    menuOrder(
      MENU_ORDER_IDS[0],
      [
        [2417, items[0], 120, 6.75],
        [2388, items[2], 85, 4.5],
      ],
      { customer_name: customers[0], notes: orderNote, ...at('11:40') }
    ),
    menuOrder(MENU_ORDER_IDS[1], [[2402, items[1], 2, 4.25]], {
      status: 'preparing',
      customer_name: customers[1],
      ...at('11:25'),
    }),
    menuOrder(MENU_ORDER_IDS[2], [[2388, items[2], 3, 4.5]], {
      status: 'completed',
      customer_name: customers[2],
      ...at('10:50'),
    }),
  ];
}

export function menuCategories(language: MobileLanguage = 'en'): Category[] {
  return TEXT[language].categories.map((name, index) => ({
    id: String(745 - index * 6),
    name,
    description: '',
    createdAt: stamp(-120),
    updatedAt: stamp(-40),
  }));
}

export function menuItem(overrides: Partial<MenuItem> = {}): MenuItem {
  return {
    id: MENU_LONG_ITEM_ID,
    categoryId: '733',
    category: TEXT.en.categories[2],
    name: TEXT.en.items[0],
    sku: 'ICED-SPANISH-LATTE-SALTED-CARAMEL-OAT-16OZ',
    description: TEXT.en.itemNote,
    salePrice: 6.75,
    isActive: true,
    imageUrl: '',
    barcode: '',
    taxRate: 11,
    stock: 0,
    trackInventory: false,
    allowBackorder: false,
    productId: MENU_LONG_ITEM_ID,
    unitCost: 1.9,
    createdAt: stamp(-80),
    updatedAt: stamp(-3),
    ...overrides,
  };
}

/**
 * By category position, then name, like the server. It sends active items only,
 * so a switched off item passed as `items` never reaches the page.
 */
export function menuItems(language: MobileLanguage = 'en'): MenuItem[] {
  const { items, itemNote, categories } = TEXT[language];
  return [
    menuItem({
      id: '2402',
      productId: '2402',
      categoryId: '745',
      category: categories[0],
      name: items[1],
      sku: 'FLAT-WHITE',
      description: '',
      salePrice: 4.25,
    }),
    menuItem({ name: items[0], description: itemNote, category: categories[2] }),
    menuItem({
      id: '2388',
      productId: '2388',
      categoryId: '691',
      category: categories[9],
      name: items[2],
      sku: 'CROISSANT-PIST',
      description: '',
      salePrice: 4.5,
    }),
  ];
}

export function menuReviews(language: MobileLanguage = 'en'): MenuReview[] {
  const [first, second, third] = TEXT[language].reviews;
  const review = (
    id: string,
    [authorName, comment]: readonly [string, string],
    rating: number,
    status: string,
    day: number
  ): MenuReview => ({
    id,
    locationId: MENU_BRANCH_IDS[0],
    authorName,
    rating,
    comment,
    status,
    createdAt: stamp(day),
    updatedAt: stamp(day),
  });
  return [
    review('871', second, 4, 'pending', -1),
    review('859', first, 5, 'approved', -4),
    review('842', third, 2, 'hidden', -9),
  ];
}

export interface MenuWorkspaceOptions {
  language?: MobileLanguage;
  session?: Omit<NonNullable<Parameters<typeof stubMobileSession>[2]>, 'language'>;
  /**
   * The page clock. `null` leaves the real one running: use it when a test loads
   * a second page, where a set clock leaves entrance animations invisible for seconds.
   */
  now?: string | Date | null;
  orders?: MenuOrder[];
  categories?: Category[];
  items?: MenuItem[];
  branchItems?: BranchMenuItemConfig[];
  branches?: Location[];
  tables?: Table[];
  banners?: MenuBanner[];
  stampCards?: MenuStampCard[];
  /** The draft the studio, pages and settings screens edit. */
  config?: Partial<MenuLayoutConfig>;
  presets?: MenuPreset[];
  currencies?: MenuCurrency[];
  reviews?: MenuReview[];
  analytics?: Omit<GetMenuAnalyticsSummaryResponse, 'counts'>;
}

export type MenuWorkspace = Required<Omit<MenuWorkspaceOptions, 'session' | 'now'>>;

function resolve(options: MenuWorkspaceOptions): MenuWorkspace {
  const language = options.language ?? 'en';
  const text = TEXT[language];
  const saved = { createdAt: stamp(-60), updatedAt: stamp(-5) };
  return {
    language,
    orders: options.orders ?? menuOrders(language),
    categories: options.categories ?? menuCategories(language),
    items: options.items ?? menuItems(language),
    branchItems: options.branchItems ?? [
      {
        id: '1507',
        locationId: '0',
        menuItemId: MENU_LONG_ITEM_ID,
        isVisible: true,
        hasPriceOverride: false,
        priceOverride: 0,
        displayOrder: 1,
        featuredBadge: '',
        dietaryTags: [],
        allergens: ['milk'],
        calories: 320,
        mediaUrls: [],
        upsellItemIds: [],
        prepMinutes: 6,
        updatedAt: stamp(-5),
      },
    ],
    branches:
      options.branches ??
      MENU_BRANCH_IDS.map((id, index) => ({
        id,
        name: text.branches[index],
        address: text.addresses[index],
        phone: '+961 1 000 014',
        isActive: true,
        ...saved,
      })).sort((a, b) => a.name.localeCompare(b.name, language)),
    tables:
      options.tables ??
      text.tables
        .map((label, index) => ({
          id: String(327 - index * 8),
          locationId: MENU_BRANCH_IDS[index === 2 ? 1 : 0],
          label,
          seats: [4, 2, 8][index],
          status: ['available', 'occupied', 'reserved'][index],
          ...saved,
        }))
        .sort((a, b) => a.label.localeCompare(b.label, language)),
    banners: options.banners ?? [
      {
        id: '416',
        title: text.bannerTitle,
        body: text.bannerBody,
        imageUrl: '',
        linkUrl: '',
        position: 0,
        isActive: true,
        startsAt: '',
        endsAt: '',
        ...saved,
      },
    ],
    stampCards: options.stampCards ?? [
      {
        id: '238',
        locationId: '0',
        title: text.stampTitle,
        description: '',
        stampsRequired: 10,
        rewardType: 'free_item',
        rewardLabel: text.stampReward,
        rewardItemId: '0',
        rewardValue: 0,
        qualifyingMinAmount: 0,
        isActive: true,
        ...saved,
      },
    ],
    config: options.config ?? {
      pages: { menu: true, about: true, gallery: false, reviews: true, offers: false },
      content: {
        about: {
          story: text.story,
          hours: text.hours,
          address: text.addresses[0],
          phone: '+961 1 000 014',
          email: 'hello@northwind.example',
          website: 'https://northwind.example',
          socials: {
            instagram: 'northwind.coffee',
            facebook: 'northwindcoffee',
            tiktok: 'northwind.coffee',
          },
        },
      },
    },
    presets: options.presets ?? [
      {
        id: '184',
        name: text.preset,
        configJson: JSON.stringify({ mode: 'dark' }),
        isSystem: false,
        ...saved,
      },
    ],
    currencies: options.currencies ?? [
      {
        id: '95',
        locationId: '0',
        code: 'USD',
        symbol: '$',
        exchangeRate: 1,
        decimalPlaces: 2,
        isDefault: true,
        isActive: true,
        position: 0,
      },
      {
        id: '91',
        locationId: '0',
        code: 'EUR',
        symbol: '€',
        exchangeRate: 0.92,
        decimalPlaces: 2,
        isDefault: false,
        isActive: true,
        position: 1,
      },
    ],
    reviews: options.reviews ?? menuReviews(language),
    analytics: options.analytics ?? {
      qrScans: 18426,
      menuViews: 15231,
      itemViews: 9817,
      addToCarts: 2644,
      checkoutStarts: 1398,
      ordersPlaced: 1127,
    },
  };
}

/**
 * Signs in and answers every read a Menus or Orders screen makes. Applies the
 * filters the server applies: order status and page, and review branch and
 * status. The server sends every branch's tables. Writes are not answered.
 * Call it before `page.goto`.
 */
export async function stubMenuWorkspace(
  page: Page,
  context: BrowserContext,
  options: MenuWorkspaceOptions = {}
): Promise<MenuWorkspace> {
  const data = resolve(options);
  const text = TEXT[data.language];
  await stubMobileSession(page, context, { ...options.session, language: data.language });
  if (options.now !== null) await page.clock.install({ time: options.now ?? MENU_NOW });

  const read = (path: string, answer: ReadAnswer): Promise<void> => stubRead(page, path, answer);
  const business = { id: '1', name: text.business, slug: MENU_SLUG };

  await read('/hub/config/v1/config', () =>
    encodeGetConfigResponse({ business, maintenance: false })
  );
  await read('/hub/config/v1/config/custom-domain', () => encodeGetCustomDomainResponse({}));
  await read('/hub/business/v1/businesses/by-slug', () =>
    encodeLookupBusinessBySlugResponse({
      business,
      locations: data.branches.map((branch) => ({
        id: branch.id,
        name: branch.name,
        slug: BRANCH_SLUGS[branch.id ?? ''] ?? `branch-${branch.id}`,
        address: branch.address,
        timezone: 'Asia/Beirut',
        isActive: branch.isActive,
      })),
    })
  );

  await read('/pos/orders', (url) => {
    const pageNumber = Number(url.searchParams.get('page') ?? 1);
    const pageSize = Number(url.searchParams.get('page_size') ?? 50);
    const orders = inStatus(data.orders, url);
    return {
      orders: orders.slice((pageNumber - 1) * pageSize, pageNumber * pageSize),
      total: orders.length,
      has_more: pageNumber * pageSize < orders.length,
      page: pageNumber,
      page_size: pageSize,
    };
  });
  await read('/pos/menu-item/v1/menu-items', () =>
    encodeListMenuItemsResponse({ items: data.items.filter((item) => item.isActive) })
  );
  await read('/erp/category/v1/categories', (url) => {
    const { rows, paging } = byOffset(data.categories, url);
    return encodeListCategoriesResponse({ categories: rows, ...paging });
  });
  await read('/pos/location/v1/locations', () =>
    encodeListLocationsResponse({ locations: data.branches })
  );
  await read('/pos/table/v1/tables', () => encodeListTablesResponse({ tables: data.tables }));

  await read('/hub/menu/v1/menu/banners', () =>
    encodeListMenuBannersResponse({ banners: data.banners })
  );
  await read('/hub/menu/v1/menu/stamp-cards', () =>
    encodeListStampCardsResponse({ cards: data.stampCards })
  );
  await read('/hub/menu/v1/menu/branch-items', () =>
    encodeListBranchMenuItemsResponse({ items: data.branchItems })
  );
  await read('/hub/menu/v1/menu/translations', () =>
    encodeListMenuTranslationsResponse({ translations: [] })
  );
  await read('/hub/menu/v1/menu/reviews', (url) => {
    const branch = Number(url.searchParams.get('location_id') ?? 0);
    const reviews = inStatus(data.reviews, url).filter(
      (review) => !branch || Number(review.locationId) === branch
    );
    return encodeListMenuReviewsResponse({ reviews });
  });
  await read('/hub/menu/v1/branding/profile', (url) => {
    const draft = JSON.stringify(data.config);
    const profile: MenuProfile = {
      id: '73',
      businessId: '1',
      locationId: url.searchParams.get('location_id') ?? '0',
      draftConfigJson: draft,
      publishedConfigJson: draft,
      customCss: '',
      publishedCustomCss: '',
      whiteLabelHideBadge: false,
      defaultLocale: 'en',
      enabledLocales: ['en', 'ar', 'fr'],
      defaultCurrency: 'USD',
      isPublished: true,
      publishedAt: stamp(-5),
      clonedFromLocationId: '0',
      createdAt: stamp(-60),
      updatedAt: stamp(-5),
    };
    return encodeGetMenuProfileResponse({ profile });
  });
  await read('/hub/menu/v1/branding/presets', () =>
    encodeListMenuPresetsResponse({ presets: data.presets })
  );
  await read('/hub/menu/v1/branding/currencies', () =>
    encodeListMenuCurrenciesResponse({ currencies: data.currencies })
  );
  await read('/hub/menu/v1/orders/table-actions', () =>
    encodeListTableActionsResponse({ actions: [] })
  );
  await read('/hub/menu/v1/analytics/summary', () =>
    encodeGetMenuAnalyticsSummaryResponse({
      ...data.analytics,
      counts: (
        [
          ['qr_scan', data.analytics.qrScans],
          ['menu_view', data.analytics.menuViews],
          ['item_view', data.analytics.itemViews],
          ['add_to_cart', data.analytics.addToCarts],
          ['checkout_start', data.analytics.checkoutStarts],
          ['order_placed', data.analytics.ordersPlaced],
        ] as const
      ).map(([eventType, count]) => ({ eventType, count })),
    })
  );

  return data;
}
