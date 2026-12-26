import { encodeListExchangeRatesResponse } from '@voxire/voxie/hub/currency/v1/types';
import { encodeListBillsResponse } from '@voxire/voxie/finance/bill/v1/types';
import { encodeListExpensesResponse } from '@voxire/voxie/finance/expenses/v1/types';
import { encodeListBrandsResponse, type Brand } from '@voxire/voxie/erp/brand/v1/types';
import { encodeListCategoriesResponse, type Category } from '@voxire/voxie/erp/category/v1/types';
import {
  encodeGetInventoryReportResponse,
  encodeGetLowStockResponse,
  encodeGetValuationResponse,
  encodeListStockLevelsResponse,
  type InventoryReportItem,
  type StockLevel,
  type ValuationItem,
} from '@voxire/voxie/erp/inventory/v1/types';
import {
  encodeListPriceListsResponse,
  type PriceList,
} from '@voxire/voxie/erp/price_list/v1/types';
import {
  encodeGetDashboardResponse,
  encodeGetProductFullResponse,
  encodeGetProductResponse,
  encodeListExpiringItemsResponse,
  encodeListProductAttributesResponse,
  encodeListProductsResponse,
  encodeListReorderSuggestionsResponse,
  type ExpiringItem,
  type Product,
  type ProductAttribute,
} from '@voxire/voxie/erp/product/v1/types';
import {
  encodeGetPurchaseOrderHistoryResponse,
  encodeGetPurchaseOrderResponse,
  encodeListPurchaseOrdersResponse,
  type PurchaseOrder,
  type PurchaseOrderHistoryEvent,
  type PurchaseOrderItem,
} from '@voxire/voxie/erp/purchase_order/v1/types';
import { encodeGetRecipeResponse, type RecipeLine } from '@voxire/voxie/erp/recipe/v1/types';
import {
  encodeGetErpSettingsResponse,
  type ErpBusinessSettings,
} from '@voxire/voxie/erp/settings/v1/types';
import {
  encodeListStockTakesResponse,
  type StockTake,
} from '@voxire/voxie/erp/stock_take/v1/types';
import {
  encodeListStockTransfersResponse,
  type StockTransfer,
} from '@voxire/voxie/erp/stock_transfer/v1/types';
import { encodeListSuppliersResponse, type Supplier } from '@voxire/voxie/erp/supplier/v1/types';
import { encodeListVariantsResponse, type Variant } from '@voxire/voxie/erp/variant/v1/types';
import { encodeListWarehousesResponse, type Warehouse } from '@voxire/voxie/erp/warehouse/v1/types';
import {
  encodeListActivityResponse,
  type ActivityEntry,
} from '@voxire/voxie/hub/activity/v1/types';
import { encodeGetMySubscriptionResponse } from '@voxire/voxie/hub/subscription/v1/types';
import type { BrowserContext, Page } from '../../fixtures';
import {
  byOffset,
  byPage,
  dayFrom,
  inStatus,
  middayFrom,
  stubRead,
  type ReadAnswer,
} from './reads';
import { ALL_APP_IDS, PORTAL_URL, stubMobileSession, type MobileLanguage } from './session';

export const ERP_URL = `${PORTAL_URL}/erp`;

/** The clock the Operations stubs assume: a Wednesday, mid month. */
export const ERP_NOW = '2026-03-11T12:00:00Z';

/** The product with the long name, a long SKU, stock in two warehouses, variants and a recipe. */
export const ERP_LONG_PRODUCT_ID = '6204';
/** Three drafts, newest first. The ids are neither positions nor in order, so an index is caught. */
export const ERP_DRAFT_ORDER_IDS = ['41', '17', '29'];
/** The approved order Goods Receiving opens with `?order=`. */
export const ERP_RECEIVABLE_ORDER_ID = '58';
/** The draft holding a line of 2.125 kg. */
export const ERP_FRACTION_ORDER_ID = '17';
/** The central warehouse, which is the default, then the branch. The list itself is in name order. */
export const ERP_WAREHOUSE_IDS = ['81', '86'];
/** The product `erpNegativeLevels` takes below zero. */
export const ERP_NEGATIVE_PRODUCT_ID = '6231';

export const erpDay = (offset = 0): string => dayFrom(ERP_NOW, offset);
const stamp = (offset = 0): string => middayFrom(ERP_NOW, offset);
const money = (value: number): number => Math.round(value * 100) / 100;

const TEXT = {
  en: {
    categories: ['Coffee beans', 'Cups and packaging', 'Syrups', 'Equipment'],
    categoryNote: 'Whole bean and ground, sold by the kilogram',
    brands: ['Cedar Roasters', 'Northwind Paper'],
    suppliers: [
      'Mediterranean Specialty Coffee Importers and Distribution',
      'Beirut Paper Works',
      'Old Harbour Syrups',
    ],
    cities: ['Beirut', 'Tripoli'],
    country: 'Lebanon',
    address: 'Port Road, Building 14, Karantina',
    warehouses: ['Karantina Central Warehouse', 'Hamra Branch Store'],
    managers: ['Rana Haddad', 'Karim Nassar'],
    products: [
      'Single origin Ethiopian Yirgacheffe whole bean coffee 1 kg',
      'Paper cup 12 oz',
      'Vanilla syrup 750 ml',
      'House espresso blend 1 kg',
      'Cup lid 12 oz',
      'Hazelnut syrup 750 ml',
      'Espresso machine, two groups',
      'Paper filter 185',
    ],
    variants: ['Ground for espresso', 'Whole bean, family size'],
    description: 'Washed, light roast, with notes of jasmine and lemon.',
    attributes: [
      ['Origin', 'Yirgacheffe, Ethiopia'],
      ['Roast', 'Light'],
    ],
    orderNote: 'Deliver before noon through the back gate.',
    transferNote: 'Weekly refill for the Hamra branch',
    stockTakeNote: 'Monthly count',
    priceLists: ['Retail', 'Wholesale partners'],
    people: ['Rana Haddad', 'Karim Nassar'],
    activity: ['Created product', 'Updated supplier', 'Received purchase order'],
  },
  ar: {
    categories: ['حبوب القهوة', 'أكواب وتغليف', 'شراب منكّه', 'معدات'],
    categoryNote: 'حبوب كاملة ومطحونة تباع بالكيلوغرام',
    brands: ['محمصة الأرز', 'ورق الشمال'],
    suppliers: [
      'الشركة المتوسطية لاستيراد القهوة المختصة وتوزيعها',
      'بيروت للورق',
      'شراب المرفأ القديم',
    ],
    cities: ['بيروت', 'طرابلس'],
    country: 'لبنان',
    address: 'طريق المرفأ، مبنى 14، الكرنتينا',
    warehouses: ['مستودع الكرنتينا المركزي', 'مخزن فرع الحمرا'],
    managers: ['رنا حداد', 'كريم نصار'],
    products: [
      'قهوة إثيوبية يرغاتشيف أحادية المصدر حبوب كاملة 1 كغ',
      'كوب ورقي 12 أونصة',
      'شراب الفانيليا 750 مل',
      'خلطة الإسبريسو الخاصة 1 كغ',
      'غطاء كوب 12 أونصة',
      'شراب البندق 750 مل',
      'آلة إسبريسو برأسين',
      'فلتر ورقي 185',
    ],
    variants: ['مطحونة للإسبريسو', 'حبوب كاملة حجم عائلي'],
    description: 'مغسولة، تحميص فاتح، بنكهة الياسمين والليمون.',
    attributes: [
      ['المنشأ', 'يرغاتشيف، إثيوبيا'],
      ['التحميص', 'فاتح'],
    ],
    orderNote: 'التسليم قبل الظهر من البوابة الخلفية.',
    transferNote: 'التعبئة الأسبوعية لفرع الحمرا',
    stockTakeNote: 'الجرد الشهري',
    priceLists: ['تجزئة', 'شركاء الجملة'],
    people: ['رنا حداد', 'كريم نصار'],
    activity: ['إنشاء منتج', 'تعديل مورد', 'استلام أمر شراء'],
  },
} as const;

export function erpProduct(overrides: Partial<Product> = {}): Product {
  return {
    id: ERP_LONG_PRODUCT_ID,
    categoryId: '311',
    supplierId: '521',
    brandId: '431',
    name: TEXT.en.products[0],
    sku: 'BEAN-ETH-YIRG-WASHED-LIGHT-1000G-2026',
    barcode: '5281234567890',
    description: '',
    unit: 'piece',
    costPrice: 14.5,
    salePrice: 29,
    stockQuantity: 0,
    lowStockThreshold: 10,
    reorderQuantity: 0,
    isActive: true,
    trackInventory: true,
    taxRate: 11,
    currency: 'USD',
    allowBackorder: false,
    leadTimeDays: 7,
    isSupply: false,
    imageUrl: '',
    createdAt: stamp(-90),
    updatedAt: stamp(-6),
    ...overrides,
  };
}

/** Name order, like the server. Stock is the sum of `levels`, so the two cannot disagree. */
export function erpProducts(
  language: MobileLanguage = 'en',
  levels: StockLevel[] = erpLevels(language)
): Product[] {
  const { products, description } = TEXT[language];
  const rows: Product[] = [
    erpProduct({ name: products[0], description, unit: 'kg' }),
    erpProduct({
      id: '6187',
      name: products[1],
      sku: 'CUP-12',
      barcode: '5281234567906',
      categoryId: '304',
      supplierId: '517',
      brandId: '426',
      costPrice: 0.08,
      salePrice: 0.2,
      lowStockThreshold: 5000,
      reorderQuantity: 20000,
    }),
    erpProduct({
      id: '6231',
      name: products[2],
      sku: 'SYR-VAN-750',
      barcode: '5281234567913',
      categoryId: '318',
      supplierId: '534',
      costPrice: 6.25,
      salePrice: 12.5,
      lowStockThreshold: 12,
      reorderQuantity: 48,
    }),
    erpProduct({
      id: '6212',
      name: products[3],
      sku: 'BEAN-HOUSE-1KG',
      barcode: '5281234567920',
      unit: 'kg',
      costPrice: 11.75,
      salePrice: 24,
      lowStockThreshold: 20,
    }),
    erpProduct({
      id: '6193',
      name: products[4],
      sku: 'LID-12',
      barcode: '5281234567937',
      categoryId: '304',
      supplierId: '517',
      brandId: '426',
      costPrice: 0.05,
      salePrice: 0.1,
      lowStockThreshold: 4000,
      reorderQuantity: 15000,
    }),
    erpProduct({
      id: '6238',
      name: products[5],
      sku: 'SYR-HAZ-750',
      barcode: '5281234567944',
      categoryId: '318',
      supplierId: '534',
      costPrice: 6.4,
      salePrice: 12.5,
      lowStockThreshold: 12,
    }),
    erpProduct({
      id: '6259',
      name: products[6],
      sku: 'EQP-ESP-2G',
      barcode: '5281234567951',
      categoryId: '327',
      costPrice: 8450,
      salePrice: 11900,
      lowStockThreshold: 1,
    }),
    erpProduct({
      id: '6246',
      name: products[7],
      sku: 'FLT-185',
      barcode: '5281234567968',
      categoryId: '304',
      supplierId: '517',
      costPrice: 0.11,
      salePrice: 0.3,
      isActive: false,
      lowStockThreshold: 0,
    }),
  ];
  return rows
    .map((row) => ({
      ...row,
      stockQuantity: levels
        .filter((level) => level.productId === row.id)
        .reduce((sum, level) => sum + (level.onHand ?? 0), 0),
    }))
    .sort((a, b) => (a.name ?? '').localeCompare(b.name ?? '', language));
}

/** By product, then location name, like the server. */
const byProductAndPlace =
  (language: MobileLanguage) =>
  (a: StockLevel, b: StockLevel): number =>
    Number(a.productId) - Number(b.productId) ||
    (a.locationName ?? '').localeCompare(b.locationName ?? '', language);

/** One product sits in two warehouses, with a fractional quantity in each. */
export function erpLevels(language: MobileLanguage = 'en'): StockLevel[] {
  const [central, branch] = TEXT[language].warehouses;
  const at = (productId: string, warehouse: 0 | 1, onHand: number): StockLevel => ({
    productId,
    locationKind: 'warehouse',
    warehouseId: ERP_WAREHOUSE_IDS[warehouse],
    locationName: warehouse === 0 ? central : branch,
    onHand,
  });
  return [
    at('6187', 0, 1250),
    at('6193', 0, 900),
    at('6204', 0, 182.375),
    at('6204', 1, 24.5),
    at('6212', 0, 8),
    at('6231', 1, 3),
    at('6238', 1, 5),
    at('6246', 0, 2400),
    at('6259', 0, 12),
  ].sort(byProductAndPlace(language));
}

/**
 * The same levels with vanilla syrup oversold, so its stock is below zero. Pass
 * it as `levels`: the products and every figure follow.
 */
export function erpNegativeLevels(language: MobileLanguage = 'en'): StockLevel[] {
  return erpLevels(language).map((level) =>
    level.productId === ERP_NEGATIVE_PRODUCT_ID ? { ...level, onHand: -3 } : level
  );
}

export function erpCategories(language: MobileLanguage = 'en'): Category[] {
  const { categories, categoryNote } = TEXT[language];
  return ['311', '304', '318', '327'].map((id, index) => ({
    id,
    name: categories[index],
    description: index === 0 ? categoryNote : '',
    createdAt: stamp(-120),
    updatedAt: stamp(-40),
  }));
}

export function erpSupplier(overrides: Partial<Supplier> = {}): Supplier {
  return {
    id: '521',
    name: TEXT.en.suppliers[0],
    email: 'orders@medcoffee.example',
    phone: '+961 1 000 014',
    address: TEXT.en.address,
    city: TEXT.en.cities[0],
    country: TEXT.en.country,
    taxId: '2039481-601',
    paymentTerms: 'net_30',
    notes: '',
    isActive: true,
    createdAt: stamp(-200),
    updatedAt: stamp(-12),
    ...overrides,
  };
}

export function erpSuppliers(language: MobileLanguage = 'en'): Supplier[] {
  const { suppliers, address, cities, country } = TEXT[language];
  const place = { address, city: cities[0], country };
  return [
    erpSupplier({ ...place, name: suppliers[0] }),
    erpSupplier({
      ...place,
      id: '517',
      name: suppliers[1],
      email: 'sales@beirutpaper.example',
      phone: '+961 1 000 027',
      city: cities[1],
      paymentTerms: 'net_15',
    }),
    erpSupplier({
      ...place,
      id: '534',
      name: suppliers[2],
      email: 'hello@harboursyrups.example',
      phone: '',
      isActive: false,
    }),
  ].sort((a, b) => (a.name ?? '').localeCompare(b.name ?? '', language));
}

export function erpWarehouses(language: MobileLanguage = 'en'): Warehouse[] {
  const { warehouses, managers, address, cities, country } = TEXT[language];
  return ERP_WAREHOUSE_IDS.map((id, index) => ({
    id,
    name: warehouses[index],
    address,
    city: cities[0],
    country,
    managerName: managers[index],
    capacity: index === 0 ? '125000' : '4000',
    isDefault: index === 0,
    isActive: true,
    createdAt: stamp(-300),
    updatedAt: stamp(-15),
  })).sort((a, b) => a.name.localeCompare(b.name, language));
}

type OrderLine = [productId: string, ordered: number, unitCost: number, received?: number];

/** Builds an order whose subtotal and total are the sum of its lines, as the server stores them. */
export function erpOrder(
  id: string,
  lines: OrderLine[],
  overrides: Partial<PurchaseOrder> = {}
): PurchaseOrder {
  const items: PurchaseOrderItem[] = lines.map(
    ([productId, ordered, unitCost, received], index) => ({
      id: String(Number(id) * 100 + index + 3),
      purchaseOrderId: id,
      productId,
      quantityOrdered: ordered,
      quantityReceived: received ?? 0,
      unitCost,
      totalCost: money(ordered * unitCost),
    })
  );
  const subtotal = money(items.reduce((sum, item) => sum + (item.totalCost ?? 0), 0));
  const taxAmount = overrides.taxAmount ?? 0;
  return {
    id,
    supplierId: '521',
    poNumber: `PO-2026-0${id}`,
    status: 'draft',
    subtotal,
    taxAmount,
    total: money(subtotal + taxAmount),
    expectedDelivery: erpDay(7),
    receivedAt: '',
    notes: '',
    createdBy: '1',
    createdAt: stamp(-1),
    updatedAt: stamp(-1),
    items,
    ...overrides,
  };
}

/** Newest first, like the server. */
export function erpOrders(language: MobileLanguage = 'en'): PurchaseOrder[] {
  const notes = TEXT[language].orderNote;
  return [
    erpOrder(
      ERP_DRAFT_ORDER_IDS[0],
      [
        ['6204', 4200, 14.5],
        ['6212', 5600, 11.75],
      ],
      { notes, taxAmount: 13937 }
    ),
    erpOrder(
      ERP_DRAFT_ORDER_IDS[1],
      [
        ['6231', 2.125, 6.25],
        ['6238', 24, 6.4],
      ],
      { supplierId: '534', createdAt: stamp(-2), expectedDelivery: erpDay(5) }
    ),
    erpOrder(ERP_DRAFT_ORDER_IDS[2], [['6187', 20000, 0.08]], {
      supplierId: '517',
      createdAt: stamp(-3),
      expectedDelivery: erpDay(9),
    }),
    erpOrder('63', [['6193', 15000, 0.05]], {
      supplierId: '517',
      status: 'sent',
      createdAt: stamp(-5),
      expectedDelivery: erpDay(2),
    }),
    erpOrder(
      ERP_RECEIVABLE_ORDER_ID,
      [
        ['6204', 60, 14.5],
        ['6212', 40, 11.75],
      ],
      { status: 'approved', notes, createdAt: stamp(-6), expectedDelivery: erpDay(1) }
    ),
    erpOrder(
      '72',
      [
        ['6231', 48, 6.25, 20],
        ['6238', 48, 6.4, 48],
      ],
      { supplierId: '534', status: 'partial', createdAt: stamp(-9), expectedDelivery: erpDay(-2) }
    ),
    erpOrder('35', [['6259', 2, 8450, 2]], {
      status: 'received',
      createdAt: stamp(-30),
      expectedDelivery: erpDay(-16),
      receivedAt: stamp(-16),
    }),
    erpOrder('90', [['6246', 1000, 0.11]], {
      supplierId: '517',
      status: 'cancelled',
      createdAt: stamp(-42),
      expectedDelivery: erpDay(-35),
    }),
  ];
}

const HISTORY_BY_STATUS: Record<string, string[]> = {
  draft: ['created'],
  sent: ['created', 'sent'],
  approved: ['created', 'sent', 'approved'],
  partial: ['created', 'sent', 'approved', 'partially_received'],
  received: ['created', 'sent', 'approved', 'received'],
  cancelled: ['created', 'cancelled'],
};

function orderHistory(order: PurchaseOrder, actorName: string): PurchaseOrderHistoryEvent[] {
  const created = new Date(order.createdAt ?? ERP_NOW).getTime();
  return (HISTORY_BY_STATUS[order.status ?? ''] ?? []).map((kind, index) => ({
    kind,
    hasActor: true,
    actorName,
    occurredAt: new Date(created + index * 3_600_000).toISOString(),
  }));
}

export function erpTransfers(language: MobileLanguage = 'en'): StockTransfer[] {
  const [central, branch] = ERP_WAREHOUSE_IDS;
  const transfer = (
    id: string,
    status: string,
    day: number,
    lines: [productId: string, quantity: number][]
  ): StockTransfer => ({
    id,
    fromWarehouseId: central,
    toWarehouseId: branch,
    status,
    notes: TEXT[language].transferNote,
    items: lines.map(([productId, quantity], index) => ({
      id: String(Number(id) * 10 + index + 4),
      transferId: id,
      productId,
      quantity,
      createdAt: stamp(day),
    })),
    createdAt: stamp(day),
    updatedAt: stamp(day),
  });
  return [
    transfer('274', 'draft', -1, [
      ['6204', 12.5],
      ['6187', 500],
    ]),
    transfer('268', 'in_transit', -2, [['6193', 400]]),
    transfer('251', 'received', -14, [['6204', 24.5]]),
  ];
}

/** One open take counted against the central warehouse's levels, and one closed. */
export function erpStockTakes(language: MobileLanguage = 'en'): StockTake[] {
  const take = (
    id: string,
    status: string,
    day: number,
    warehouseId: string,
    lines: [productId: string, expected: number, counted: number][]
  ): StockTake => ({
    id,
    warehouseId,
    status,
    notes: TEXT[language].stockTakeNote,
    items: lines.map(([productId, expectedQty, countedQty], index) => ({
      id: String(Number(id) * 10 + index + 2),
      stockTakeId: id,
      productId,
      expectedQty,
      countedQty,
      variance: countedQty - expectedQty,
      createdAt: stamp(day),
    })),
    startedAt: stamp(day),
    completedAt: status === 'completed' ? stamp(day + 1) : '',
    createdAt: stamp(day),
  });
  return [
    take('136', 'in_progress', -1, ERP_WAREHOUSE_IDS[0], [
      ['6204', 182.375, 180],
      ['6187', 1250, 1250],
      ['6212', 8, 9],
    ]),
    take('121', 'completed', -28, ERP_WAREHOUSE_IDS[1], [['6204', 26, 24.5]]),
  ];
}

export function erpVariants(language: MobileLanguage = 'en'): Variant[] {
  const { variants } = TEXT[language];
  return variants
    .map((name, index) => ({
      id: index === 0 ? '743' : '738',
      productId: ERP_LONG_PRODUCT_ID,
      name,
      sku: index === 0 ? 'BEAN-ETH-YIRG-WASHED-LIGHT-GROUND-1000G' : 'BEAN-ETH-5KG',
      barcode: index === 0 ? '5281234568019' : '5281234568026',
      costPrice: index === 0 ? 15.25 : 68,
      salePrice: index === 0 ? 31 : 129,
      stockQuantity: index === 0 ? 40 : 6,
      attributes: JSON.stringify(index === 0 ? { grind: 'espresso' } : { size: '5 kg' }),
      isActive: true,
      createdAt: stamp(-60),
      updatedAt: stamp(-7),
    }))
    .sort((a, b) => a.name.localeCompare(b.name, language));
}

const isLow = (product: Product): boolean =>
  Boolean(product.isActive && product.trackInventory) &&
  (product.stockQuantity ?? 0) <= (product.lowStockThreshold ?? 0);
const shortage = (product: Product): number =>
  (product.stockQuantity ?? 0) - (product.lowStockThreshold ?? 0);
const stockValue = (product: Product): number =>
  money((product.stockQuantity ?? 0) * (product.costPrice ?? 0));

/** Active products that track stock, as the inventory report counts them. */
function reportRows(products: Product[]): InventoryReportItem[] {
  return products
    .filter((product) => product.isActive && product.trackInventory)
    .map((product) => ({
      productId: product.id,
      productName: product.name,
      sku: product.sku,
      unit: product.unit,
      stockQuantity: product.stockQuantity,
      lowStockThreshold: product.lowStockThreshold,
      reorderQuantity: product.reorderQuantity,
      costPrice: product.costPrice,
      salePrice: product.salePrice,
      stockValue: stockValue(product),
      isLowStock: isLow(product),
    }));
}

/** Active, tracked stock on hand, grouped by category and warehouse, largest value first. */
function valuationRows(data: ErpWorkspace): ValuationItem[] {
  const groups = new Map<string, ValuationItem>();
  for (const level of data.levels) {
    const product = data.products.find((row) => row.id === level.productId);
    if (!product?.isActive || !product.trackInventory || (level.onHand ?? 0) <= 0) continue;
    const category = data.categories.find((row) => row.id === product.categoryId);
    const categoryName = category?.name ?? 'Uncategorized';
    const key = `${categoryName}|${level.locationName}`;
    const group = groups.get(key);
    const value = money((group?.totalValue ?? 0) + (level.onHand ?? 0) * (product.costPrice ?? 0));
    groups.set(key, {
      categoryName,
      warehouseName: level.locationName,
      totalItems: String(Number(group?.totalItems ?? 0) + 1),
      totalValue: value,
      totalCost: value,
    });
  }
  return [...groups.values()].sort((a, b) => (b.totalValue ?? 0) - (a.totalValue ?? 0));
}

const sumOf = (values: (number | undefined)[]): number =>
  money(values.reduce<number>((sum, value) => sum + (value ?? 0), 0));

/** Open means draft, sent or partial: the server leaves approved orders out of this figure. */
const OPEN_ORDER = ['draft', 'sent', 'partial'];

/** The five categories with the most active products. A tie goes to the lower id. */
function topCategories(data: ErpWorkspace, active: Product[]) {
  const counts = new Map<number, number>();
  for (const product of active) {
    const id = Number(product.categoryId ?? 0);
    counts.set(id, (counts.get(id) ?? 0) + 1);
  }
  return [...counts]
    .sort(([idA, a], [idB, b]) => b - a || idA - idB)
    .slice(0, 5)
    .map(([id, productCount]) => ({
      name: data.categories.find((row) => Number(row.id) === id)?.name ?? 'Uncategorized',
      productCount,
    }));
}

function dashboard(data: ErpWorkspace) {
  const active = data.products.filter((product) => product.isActive);
  const low = active
    .filter(isLow)
    .sort((a, b) => shortage(a) - shortage(b) || Number(a.id) - Number(b.id));
  return {
    totalProducts: active.length,
    lowStockCount: low.length,
    pendingOrders: data.orders.filter((order) => OPEN_ORDER.includes(order.status ?? '')).length,
    totalSuppliers: data.suppliers.filter((supplier) => supplier.isActive).length,
    inventoryValue: sumOf(valuationRows(data).map((row) => row.totalValue)),
    lowStockItems: low.slice(0, 5).map((product) => ({
      productId: product.id,
      name: product.name,
      sku: product.sku,
      currentStock: product.stockQuantity,
      reorderPoint: product.lowStockThreshold,
      warehouseName: '',
    })),
    recentOrders: data.orders.slice(0, 5).map((order) => ({
      id: order.id,
      poNumber: order.poNumber,
      supplierName: data.suppliers.find((row) => row.id === order.supplierId)?.name ?? 'Unknown',
      status: order.status,
      total: order.total,
      createdAt: order.createdAt,
    })),
    topCategories: topCategories(data, active),
  };
}

/** The low stock products, each at its reorder quantity or, without one, twice its threshold. */
function reorderSuggestions(products: Product[]) {
  return products
    .filter(isLow)
    .sort((a, b) => shortage(a) - shortage(b) || Number(a.id) - Number(b.id))
    .map((product) => ({
      productId: product.id,
      name: product.name,
      sku: product.sku,
      currentStock: product.stockQuantity,
      reorderPoint: product.lowStockThreshold,
      suggestedQuantity: product.reorderQuantity || (product.lowStockThreshold ?? 0) * 2,
      avgDailySales: 0,
      leadTimeDays: 0,
      confidence: 'low',
    }));
}

export interface ErpWorkspaceOptions {
  language?: MobileLanguage;
  session?: Omit<NonNullable<Parameters<typeof stubMobileSession>[2]>, 'language'>;
  /**
   * The page clock. `null` leaves the real one running: use it when a test loads
   * a second page, where a set clock leaves entrance animations invisible for seconds.
   */
  now?: string | Date | null;
  settings?: ErpBusinessSettings;
  products?: Product[];
  levels?: StockLevel[];
  attributes?: ProductAttribute[];
  categories?: Category[];
  brands?: Brand[];
  priceLists?: PriceList[];
  variants?: Variant[];
  suppliers?: Supplier[];
  warehouses?: Warehouse[];
  /** With their lines. The list answer drops them, as the server's does. */
  orders?: PurchaseOrder[];
  transfers?: StockTransfer[];
  stockTakes?: StockTake[];
  /**
   * The server answers this report empty until it tracks batches. These rows
   * exist so the table itself can be checked.
   */
  expiring?: ExpiringItem[];
  recipeLines?: RecipeLine[];
  activity?: ActivityEntry[];
}

export type ErpWorkspace = Required<Omit<ErpWorkspaceOptions, 'session' | 'now'>>;

function resolve(options: ErpWorkspaceOptions): ErpWorkspace {
  const language = options.language ?? 'en';
  const text = TEXT[language];
  const levels = options.levels ?? erpLevels(language);
  const products = options.products ?? erpProducts(language, levels);
  const named = (id: string): string => products.find((row) => row.id === id)?.name ?? '';
  return {
    language,
    settings: options.settings ?? {
      id: '7',
      businessId: '1',
      currency: 'USD',
      taxRate: 11,
      lowStockThreshold: 10,
      defaultWarehouseId: ERP_WAREHOUSE_IDS[0],
      notifyOnLowStock: true,
      notifyOnExpiry: true,
      createdAt: stamp(-300),
      updatedAt: stamp(-30),
    },
    products,
    levels,
    attributes:
      options.attributes ??
      text.attributes.map(([name, value], index) => ({
        id: String(911 + index * 4),
        name,
        value,
        position: index,
      })),
    categories: options.categories ?? erpCategories(language),
    brands:
      options.brands ??
      ['431', '426'].map((id, index) => ({
        id,
        name: text.brands[index],
        logoUrl: '',
        description: '',
        productCount: String(products.filter((row) => row.brandId === id).length),
        createdAt: stamp(-150),
        updatedAt: stamp(-50),
      })),
    priceLists:
      options.priceLists ??
      ['663', '657'].map((id, index) => ({
        id,
        name: text.priceLists[index],
        currency: 'USD',
        isDefault: index === 0,
        createdAt: stamp(-140),
        updatedAt: stamp(-20),
      })),
    variants: options.variants ?? erpVariants(language),
    suppliers: options.suppliers ?? erpSuppliers(language),
    warehouses: options.warehouses ?? erpWarehouses(language),
    orders: options.orders ?? erpOrders(language),
    transfers: options.transfers ?? erpTransfers(language),
    stockTakes: options.stockTakes ?? erpStockTakes(language),
    expiring:
      options.expiring ??
      (
        [
          ['6204', '1108', 4, 24.5, 1],
          ['6231', '1093', 19, 3, 1],
        ] as const
      ).map(([productId, batchId, day, quantity, warehouse]) => ({
        productId,
        name: named(productId),
        sku: products.find((row) => row.id === productId)?.sku ?? '',
        batchId,
        expiryDate: erpDay(day),
        quantity,
        warehouseName: text.warehouses[warehouse],
      })),
    recipeLines: options.recipeLines ?? [
      {
        ingredientProductId: '6212',
        ingredientName: named('6212'),
        ingredientUnit: 'kg',
        ingredientTracksInventory: true,
        quantity: 0.018,
      },
      {
        ingredientProductId: '6187',
        ingredientName: named('6187'),
        ingredientUnit: 'piece',
        ingredientTracksInventory: true,
        quantity: 1,
      },
    ],
    activity:
      options.activity ??
      (['product', 'supplier', 'purchase_order'] as const).map((entityType, index) => ({
        id: String(8841 - index * 7),
        app: 'erp',
        entityType,
        entityId: ['6204', '517', '35'][index],
        action: ['created', 'updated', 'received'][index],
        description: text.activity[index],
        userId: '1',
        userName: text.people[index % 2],
        createdAt: stamp(-1 - index),
      })),
  };
}

/** The rows a product search or category filter leaves. */
function matching(products: Product[], url: URL): Product[] {
  const search = (url.searchParams.get('search') ?? '').trim().toLowerCase();
  const category = Number(url.searchParams.get('category_id') ?? 0);
  return products.filter(
    (product) =>
      (!category || Number(product.categoryId) === category) &&
      (!search ||
        [product.name, product.sku, product.barcode].some((value) =>
          value?.toLowerCase().includes(search)
        ))
  );
}

/**
 * Signs in and answers every read an Operations screen makes. The dashboard,
 * inventory, valuation, low stock and reorder figures are worked out from the
 * products, levels and orders given, with the server's own rules.
 *
 * Applies the filters the server applies: product search and category, order
 * status, a variant's product, level product ids, and paging. Writes are not
 * answered. Call it before `page.goto`.
 */
export async function stubErpWorkspace(
  page: Page,
  context: BrowserContext,
  options: ErpWorkspaceOptions = {}
): Promise<ErpWorkspace> {
  const data = resolve(options);
  await stubMobileSession(page, context, { ...options.session, language: data.language });
  if (options.now !== null) await page.clock.install({ time: options.now ?? ERP_NOW });

  const read = (path: string, answer: ReadAnswer): Promise<void> => stubRead(page, path, answer);
  const personName = TEXT[data.language].people[0];

  await read('/hub/currency/v1/rates', () =>
    encodeListExchangeRatesResponse({ baseCurrency: 'USD', rates: [] })
  );
  await read('/hub/subscription/v1/my', () =>
    encodeGetMySubscriptionResponse({
      subscription: {
        id: '1',
        planName: 'Business',
        planSlug: 'business',
        apps: options.session?.appIds ?? ALL_APP_IDS,
        status: 'active',
        seatCount: 5,
      },
    })
  );
  await read('/erp/settings/v1/settings', () =>
    encodeGetErpSettingsResponse({ settings: data.settings })
  );
  await read('/hub/activity/v1/activity', (url) =>
    encodeListActivityResponse({
      activities: byOffset(data.activity, url).rows,
      total: data.activity.length,
    })
  );

  // Catalogue.
  await read('/erp/product/v1/dashboard', () => encodeGetDashboardResponse(dashboard(data)));
  await read('/erp/product/v1/products', (url) => {
    const { rows, paging } = byOffset(matching(data.products, url), url, 50);
    return encodeListProductsResponse({
      products: rows,
      hasMore: paging.hasMore,
      page: Math.floor(paging.offset / paging.limit) + 1,
      pageSize: paging.limit,
      total: paging.total,
    });
  });
  await read('/erp/product/v1/products/:id', (_url, id) => {
    const product = data.products.find((row) => row.id === id);
    return product ? encodeGetProductResponse({ product }) : null;
  });
  await read('/erp/product/v1/products/:id/full', (_url, id) => {
    const product = data.products.find((row) => row.id === id);
    return product ? encodeGetProductFullResponse({ product }) : null;
  });
  await read('/erp/product/v1/products/:id/attributes', (_url, id) =>
    encodeListProductAttributesResponse({
      attributes: id === ERP_LONG_PRODUCT_ID ? data.attributes : [],
    })
  );
  await read('/erp/category/v1/categories', (url) => {
    const { rows, paging } = byOffset(data.categories, url, 20);
    return encodeListCategoriesResponse({ categories: rows, ...paging });
  });
  await read('/erp/brand/v1/brands', (url) => {
    const { rows, paging } = byOffset(data.brands, url, 20);
    return encodeListBrandsResponse({ brands: rows, ...paging });
  });
  await read('/erp/price-list/v1/price-lists', (url) => {
    const { rows, paging } = byOffset(data.priceLists, url);
    return encodeListPriceListsResponse({ priceLists: rows, ...paging });
  });
  await read('/erp/variant/v1/variants', (url) => {
    const product = Number(url.searchParams.get('product_id') ?? 0);
    const variants = data.variants.filter((row) => !product || Number(row.productId) === product);
    const { rows, paging } = byOffset(variants, url, 50);
    return encodeListVariantsResponse({ variants: rows, ...paging });
  });
  await read('/erp/recipe/v1/recipes/:id', (_url, id) => {
    const lines = id === ERP_LONG_PRODUCT_ID ? data.recipeLines : [];
    return encodeGetRecipeResponse({
      recipe: {
        productId: id,
        version: lines.length ? 3 : 0,
        lines,
        updatedAt: lines.length ? stamp(-4) : '',
      },
    });
  });

  // Stock.
  await read('/erp/warehouse/v1/warehouses', (url) => {
    const { rows, paging } = byOffset(data.warehouses, url);
    return encodeListWarehousesResponse({ warehouses: rows, ...paging });
  });
  await read('/erp/inventory/v1/report', (url) => {
    const all = reportRows(data.products);
    const { rows, paging } = byOffset(all, url);
    const totalValue = sumOf(all.map((row) => row.stockValue));
    return encodeGetInventoryReportResponse({ items: rows, totalValue, ...paging });
  });
  await read('/erp/inventory/v1/low-stock', (url) => {
    const low = reportRows(data.products)
      .filter((row) => row.isLowStock)
      .sort((a, b) => (a.stockQuantity ?? 0) - (b.stockQuantity ?? 0));
    const { rows, paging } = byOffset(low, url);
    return encodeGetLowStockResponse({ items: rows, count: low.length, ...paging });
  });
  await read('/erp/inventory/v1/valuation', (url) => {
    const all = valuationRows(data);
    const { rows, paging } = byOffset(all, url);
    const totalValue = sumOf(all.map((row) => row.totalValue));
    return encodeGetValuationResponse({ items: rows, totalValue, ...paging });
  });
  await read('/erp/inventory/v1/levels', (url) => {
    const ids = (url.searchParams.get('product_ids') ?? '').split(',');
    return encodeListStockLevelsResponse({
      items: data.levels
        .filter((level) => level.onHand && ids.includes(level.productId ?? ''))
        .sort(byProductAndPlace(data.language)),
    });
  });
  await read('/erp/stock-transfer/v1/stock-transfers', (url) => {
    const { rows, paging } = byPage(data.transfers, url);
    return encodeListStockTransfersResponse({ stockTransfers: rows, ...paging });
  });
  await read('/erp/stock-take/v1/stock-takes', (url) => {
    const { rows, paging } = byPage(data.stockTakes, url);
    return encodeListStockTakesResponse({ stockTakes: rows, ...paging });
  });
  await read('/erp/product/v1/reorder-suggestions', () =>
    encodeListReorderSuggestionsResponse({
      suggestions: reorderSuggestions(data.products),
      hasMore: false,
      limit: 0,
      offset: 0,
      total: 0,
    })
  );
  await read('/erp/product/v1/expiry', () =>
    encodeListExpiringItemsResponse({
      items: data.expiring,
      hasMore: false,
      limit: 0,
      offset: 0,
      total: data.expiring.length,
    })
  );

  // Purchasing.
  await read('/erp/supplier/v1/suppliers', (url) => {
    const { rows, paging } = byPage(data.suppliers, url);
    return encodeListSuppliersResponse({ suppliers: rows, ...paging });
  });
  await read('/erp/purchase-order/v1/purchase-orders', (url) => {
    const { rows, paging } = byPage(inStatus(data.orders, url), url);
    return encodeListPurchaseOrdersResponse({
      purchaseOrders: rows.map((order) => ({ ...order, items: undefined })),
      ...paging,
    });
  });
  await read('/erp/purchase-order/v1/purchase-orders/:id', (_url, id) => {
    const purchaseOrder = data.orders.find((order) => order.id === id);
    if (!purchaseOrder) return null;
    // No order here names a location, and then the server sends none.
    return encodeGetPurchaseOrderResponse({ purchaseOrder, createdByName: personName });
  });
  await read('/erp/purchase-order/v1/purchase-orders/:id/history', (_url, id) => {
    const order = data.orders.find((row) => row.id === id);
    return order
      ? encodeGetPurchaseOrderHistoryResponse({ events: orderHistory(order, personName) })
      : null;
  });

  // A supplier's history, read from Finance.
  await read('/finance/bill/v1/bills', (url) => {
    const { paging } = byPage([], url);
    return encodeListBillsResponse({ bills: [], ...paging });
  });
  await read('/finance/expenses/v1/expenses', (url) => {
    const { paging } = byPage([], url);
    return encodeListExpensesResponse({ expenses: [], ...paging });
  });

  return data;
}
