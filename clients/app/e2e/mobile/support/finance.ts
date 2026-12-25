import { encodeListCustomersResponse, type Customer } from '@voxire/voxie/crm/customer/v1/types';
import { encodeListContractsResponse, type Contract } from '@voxire/voxie/crm/sales/v1/types';
import {
  encodeListPurchaseOrdersResponse,
  type PurchaseOrder,
} from '@voxire/voxie/erp/purchase_order/v1/types';
import { encodeListSuppliersResponse, type Supplier } from '@voxire/voxie/erp/supplier/v1/types';
import { encodeListAccountsResponse, type Account } from '@voxire/voxie/finance/account/v1/types';
import {
  encodeListBankAccountsResponse,
  type BankAccount,
} from '@voxire/voxie/finance/bank_account/v1/types';
import { encodeListBillsResponse, type Bill } from '@voxire/voxie/finance/bill/v1/types';
import {
  encodeGetFinanceDashboardResponse,
  type GetFinanceDashboardResponse,
} from '@voxire/voxie/finance/dashboard/v1/types';
import {
  encodeGetExpenseResponse,
  encodeListExpenseCategoriesResponse,
  encodeListExpensesResponse,
  type Expense,
  type ExpenseCategory,
} from '@voxire/voxie/finance/expenses/v1/types';
import {
  encodeGetInvoiceResponse,
  encodeListInvoicesResponse,
  type InvoiceDetail,
  type InvoiceItem,
  type InvoiceSummary,
  type Payment,
} from '@voxire/voxie/finance/invoices/v1/types';
import {
  encodeListJournalEntriesResponse,
  type JournalEntry,
} from '@voxire/voxie/finance/journal/v1/types';
import { encodeListQuotesResponse, type Quote } from '@voxire/voxie/finance/quote/v1/types';
import {
  encodeListRecurringInvoicesResponse,
  type RecurringInvoice,
} from '@voxire/voxie/finance/recurring_invoice/v1/types';
import {
  encodeGetPLReportResponse,
  encodeGetTaxReportResponse,
  encodeListTaxConfigResponse,
  type GetPLReportResponse,
  type GetTaxReportResponse,
  type TaxConfig,
} from '@voxire/voxie/finance/report/v1/types';
import {
  encodeFinanceSettings,
  type FinanceSettings,
} from '@voxire/voxie/finance/settings/v1/types';
import {
  encodeGetBalanceSheetResponse,
  encodeGetDailyCashFlowResponse,
  type DailyCashFlow,
  type GetBalanceSheetResponse,
} from '@voxire/voxie/finance/statement/v1/types';
import { encodeListProjectsResponse, type Project } from '@voxire/voxie/flow/project/v2/types';
import {
  encodeListTimeEntriesResponse,
  type TimeEntryPayload,
} from '@voxire/voxie/hr/time_entry/v1/types';
import { encodeGetMySubscriptionResponse } from '@voxire/voxie/hub/subscription/v1/types';
import type { BrowserContext, Page, Route } from '../../fixtures';
import { ALL_APP_IDS, PORTAL_URL, stubMobileSession, type MobileLanguage } from './session';

export const FINANCE_URL = `${PORTAL_URL}/finance`;

/** The clock the finance stubs assume: a Wednesday, mid month. */
export const FIN_NOW = '2026-03-11T10:00:00Z';

/** Ids are far from list positions on purpose, so a row that shows its index is caught. */
export const FIN_INVOICE_ID = '4218';
export const FIN_INVOICE_IDS = ['4218', '4231', '4207', '4240'];
export const FIN_EXPENSE_ID = '5163';
export const FIN_EXPENSE_IDS = ['5163', '5149', '5171', '5122'];
export const FIN_BILL_IDS = ['7304', '7319', '7288', '7342'];
export const FIN_CATEGORY_IDS = ['31', '34', '38', '42'];
export const FIN_ACCOUNT_IDS = ['1010', '1200', '2010', '3010', '4010', '6010'];
export const FIN_BANK_ACCOUNT_IDS = ['81', '86'];
export const FIN_SUPPLIER_IDS = ['611', '624', '637'];
export const FIN_CUSTOMER_IDS = ['911', '927', '934'];
export const FIN_PROJECT_ID = '52';

/** `YYYY-MM-DD`, `offset` days from the stubbed today. */
export function finDay(offset = 0, now: string | Date = FIN_NOW): string {
  const day = new Date(now);
  day.setUTCDate(day.getUTCDate() + offset);
  return day.toISOString().slice(0, 10);
}

const TEXT = {
  en: {
    company: 'Two Shots Coffee',
    clients: [
      'Mediterranean Hospitality and Catering Services Company',
      'Cedar Roastery',
      'Bright Mornings Bakery',
      'Harbour View Hotel',
    ],
    suppliers: [
      'Levant Specialty Coffee Importers and Distributors',
      'Beirut Dairy Cooperative',
      'North Coast Packaging',
    ],
    categories: ['Ingredients and supplies', 'Rent', 'Equipment maintenance', 'Marketing'],
    expenses: [
      'Quarterly espresso machine maintenance and replacement parts for both branches',
      'Oat milk and pastries',
      'Spring menu photography',
      'March rent, Hamra branch',
    ],
    items: ['Catering for the annual partner conference, two days', 'Barista service on site'],
    itemUnits: ['event', 'hour'],
    invoiceNotes: 'Payment by bank transfer within 30 days.',
    bills: ['Green coffee, 40 bags', 'Milk deliveries for February', 'Paper cups', 'Cold storage'],
    accounts: [
      'Cash on hand',
      'Accounts receivable',
      'Accounts payable',
      'Owner equity',
      'Coffee sales',
      'Operating expenses',
    ],
    banks: ['Operating account', 'Payroll reserve'],
    bankName: 'Bank of Beirut and the Arab Countries',
    feeds: ['Transfer from Bright Mornings Bakery', 'Card settlement', 'Dairy cooperative payment'],
    journal: ['March rent, Hamra branch', 'Income from Bright Mornings Bakery'],
    taxes: ['Value added tax', 'Zero rated'],
    project: 'Branch opening in Jounieh',
    plan: 'Weekly coffee supply',
    timeEntry: 'Opening checklist and supplier visits',
    customers: [
      ['Maria-Christina', 'Abou Ghazaleh-Papadopoulos'],
      ['Karim', 'Haddad'],
      ['Nour', 'Saab'],
    ],
  },
  ar: {
    company: 'تو شوتس كوفي',
    clients: [
      'شركة المتوسط للضيافة وخدمات التموين والفعاليات',
      'محمصة الأرز',
      'مخبز الصباح',
      'فندق إطلالة المرفأ',
    ],
    suppliers: [
      'شركة المشرق لاستيراد وتوزيع القهوة المختصة',
      'تعاونية ألبان بيروت',
      'تغليف الساحل الشمالي',
    ],
    categories: ['المكونات واللوازم', 'الإيجار', 'صيانة المعدات', 'التسويق'],
    expenses: [
      'الصيانة الفصلية لماكينات الإسبريسو وقطع الغيار للفرعين',
      'حليب الشوفان والمعجنات',
      'تصوير قائمة الربيع',
      'إيجار آذار، فرع الحمرا',
    ],
    items: ['تموين المؤتمر السنوي للشركاء ليومين', 'خدمة باريستا في الموقع'],
    itemUnits: ['فعالية', 'ساعة'],
    invoiceNotes: 'الدفع بتحويل مصرفي خلال 30 يومًا.',
    bills: ['بن أخضر، 40 كيسًا', 'توصيل الحليب لشهر شباط', 'أكواب ورقية', 'التخزين المبرد'],
    accounts: [
      'النقد في الصندوق',
      'الذمم المدينة',
      'الذمم الدائنة',
      'حقوق المالك',
      'مبيعات القهوة',
      'المصاريف التشغيلية',
    ],
    banks: ['الحساب التشغيلي', 'احتياطي الرواتب'],
    bankName: 'بنك بيروت والبلاد العربية',
    feeds: ['تحويل من مخبز الصباح', 'تسوية البطاقات', 'دفعة لتعاونية الألبان'],
    journal: ['إيجار آذار، فرع الحمرا', 'إيراد من مخبز الصباح'],
    taxes: ['ضريبة القيمة المضافة', 'خاضع لنسبة الصفر'],
    project: 'افتتاح فرع جونية',
    plan: 'توريد القهوة الأسبوعي',
    timeEntry: 'قائمة الافتتاح وزيارات الموردين',
    customers: [
      ['ماريا كريستينا', 'أبو غزالة'],
      ['كريم', 'حداد'],
      ['نور', 'صعب'],
    ],
  },
} as const;

const stamp = (offset = 0): string => `${finDay(offset)}T08:00:00Z`;

export function finInvoice(overrides: Partial<InvoiceSummary> = {}): InvoiceSummary {
  return {
    id: FIN_INVOICE_ID,
    invoiceNumber: 'INV-2026-0418',
    clientName: TEXT.en.clients[0],
    status: 'sent',
    issueDate: finDay(-9),
    dueDate: finDay(21),
    currency: 'USD',
    total: 128450.42,
    amountPaid: 28450.25,
    amountDue: 100000.17,
    createdAt: stamp(-9),
    ...overrides,
  };
}

/** One sent and partly paid, one overdue, one paid and one draft. The first is six figures. */
export function finInvoices(language: MobileLanguage = 'en'): InvoiceSummary[] {
  const { clients } = TEXT[language];
  return [
    finInvoice({ clientName: clients[0], projectId: FIN_PROJECT_ID }),
    finInvoice({
      id: FIN_INVOICE_IDS[1],
      invoiceNumber: 'INV-2026-0431',
      clientName: clients[1],
      status: 'overdue',
      issueDate: finDay(-40),
      dueDate: finDay(-10),
      total: 1840.4,
      amountPaid: 0,
      amountDue: 1840.4,
    }),
    finInvoice({
      id: FIN_INVOICE_IDS[2],
      invoiceNumber: 'INV-2026-0407',
      clientName: clients[2],
      status: 'paid',
      issueDate: finDay(-25),
      dueDate: finDay(-3),
      paidDate: finDay(-4),
      total: 96320.75,
      amountPaid: 96320.75,
      amountDue: 0,
    }),
    finInvoice({
      id: FIN_INVOICE_IDS[3],
      invoiceNumber: 'INV-2026-0440',
      clientName: clients[3],
      status: 'draft',
      issueDate: finDay(-1),
      dueDate: finDay(29),
      total: 2300,
      amountPaid: 0,
      amountDue: 2300,
    }),
  ];
}

export function finInvoiceLine(overrides: Partial<InvoiceItem> = {}): InvoiceItem {
  return {
    description: TEXT.en.items[0],
    quantity: 1,
    unit: TEXT.en.itemUnits[0],
    unitPrice: 112500,
    taxRate: 11,
    discountPct: 0,
    sortOrder: '1',
    total: 112500,
    ...overrides,
  };
}

/** The first invoice in full: two lines whose sum, tax and total agree. */
export function finInvoiceDetail(
  language: MobileLanguage = 'en',
  overrides: Partial<InvoiceDetail> = {}
): InvoiceDetail {
  const text = TEXT[language];
  return {
    ...finInvoices(language)[0],
    ownerId: '1',
    customerId: FIN_CUSTOMER_IDS[0],
    clientEmail: 'accounts@mediterranean-hospitality.example',
    clientAddress: 'Hamra, Beirut',
    subtotal: 115721.1,
    discountType: 'none',
    discountValue: 0,
    discountAmount: 0,
    taxAmount: 12729.32,
    notes: text.invoiceNotes,
    updatedAt: stamp(-2),
    items: [
      finInvoiceLine({ description: text.items[0], unit: text.itemUnits[0] }),
      finInvoiceLine({
        description: text.items[1],
        unit: text.itemUnits[1],
        quantity: 90,
        unitPrice: 35.79,
        sortOrder: '2',
        total: 3221.1,
      }),
    ],
    ...overrides,
  };
}

export function finPayment(overrides: Partial<Payment> = {}): Payment {
  return {
    id: '8801',
    amount: 28450.25,
    currency: 'USD',
    paymentDate: finDay(-2),
    method: 'bank_transfer',
    reference: 'TRF-90117',
    ...overrides,
  };
}

export function finExpense(overrides: Partial<Expense> = {}): Expense {
  return {
    id: FIN_EXPENSE_ID,
    ownerId: '1',
    categoryId: FIN_CATEGORY_IDS[2],
    amount: 1284.6,
    currency: 'USD',
    description: TEXT.en.expenses[0],
    vendor: TEXT.en.suppliers[0],
    supplierId: FIN_SUPPLIER_IDS[0],
    supplierName: TEXT.en.suppliers[0],
    paymentMethod: 'card',
    isTaxDeductible: true,
    taxAmount: 127.3,
    expenseDate: finDay(-1),
    status: 'pending',
    reference: 'EXP-0163',
    createdAt: stamp(-1),
    updatedAt: stamp(-1),
    ...overrides,
  };
}

/** Four expenses inside the stubbed month: one pending, two approved, one rejected. */
export function finExpenses(language: MobileLanguage = 'en'): Expense[] {
  const { expenses, suppliers } = TEXT[language];
  return [
    finExpense({
      description: expenses[0],
      vendor: suppliers[0],
      supplierName: suppliers[0],
    }),
    finExpense({
      id: FIN_EXPENSE_IDS[1],
      categoryId: FIN_CATEGORY_IDS[0],
      description: expenses[1],
      vendor: suppliers[1],
      supplierId: FIN_SUPPLIER_IDS[1],
      supplierName: suppliers[1],
      amount: 86.45,
      taxAmount: 0,
      paymentMethod: 'cash',
      status: 'approved',
      expenseDate: finDay(-3),
      reference: 'EXP-0149',
    }),
    finExpense({
      id: FIN_EXPENSE_IDS[2],
      categoryId: FIN_CATEGORY_IDS[3],
      description: expenses[2],
      vendor: '',
      supplierId: undefined,
      supplierName: undefined,
      amount: 340,
      status: 'rejected',
      expenseDate: finDay(-5),
      reference: 'EXP-0171',
    }),
    finExpense({
      id: FIN_EXPENSE_IDS[3],
      categoryId: FIN_CATEGORY_IDS[1],
      description: expenses[3],
      vendor: '',
      supplierId: undefined,
      supplierName: undefined,
      amount: 12750,
      taxAmount: 1263.51,
      paymentMethod: 'bank_transfer',
      status: 'approved',
      expenseDate: finDay(-9),
      reference: 'EXP-0122',
    }),
  ];
}

export function finCategory(overrides: Partial<ExpenseCategory> = {}): ExpenseCategory {
  return {
    id: FIN_CATEGORY_IDS[0],
    ownerId: '1',
    name: TEXT.en.categories[0],
    color: '#10b981',
    createdAt: stamp(-200),
    ...overrides,
  };
}

export function finCategories(language: MobileLanguage = 'en'): ExpenseCategory[] {
  const colors = ['#10b981', '#6366f1', '#f59e0b', '#ec4899'];
  return TEXT[language].categories.map((name, index) =>
    finCategory({ id: FIN_CATEGORY_IDS[index], name, color: colors[index] })
  );
}

export function finBill(overrides: Partial<Bill> = {}): Bill {
  return {
    id: FIN_BILL_IDS[0],
    ownerId: '1',
    supplierId: FIN_SUPPLIER_IDS[0],
    supplierName: TEXT.en.suppliers[0],
    amount: 104320.8,
    currency: 'USD',
    dueDate: finDay(12),
    status: 'pending',
    description: TEXT.en.bills[0],
    createdAt: stamp(-6),
    updatedAt: stamp(-6),
    ...overrides,
  };
}

/** Two pending, one overdue and one paid. */
export function finBills(language: MobileLanguage = 'en'): Bill[] {
  const { bills, suppliers } = TEXT[language];
  return [
    finBill({ supplierName: suppliers[0], description: bills[0] }),
    finBill({
      id: FIN_BILL_IDS[1],
      supplierId: FIN_SUPPLIER_IDS[1],
      supplierName: suppliers[1],
      description: bills[1],
      amount: 918.35,
      dueDate: finDay(-4),
      status: 'overdue',
    }),
    finBill({
      id: FIN_BILL_IDS[2],
      supplierId: FIN_SUPPLIER_IDS[2],
      supplierName: suppliers[2],
      description: bills[2],
      amount: 412.5,
      dueDate: finDay(5),
      status: 'pending',
    }),
    finBill({
      id: FIN_BILL_IDS[3],
      supplierId: FIN_SUPPLIER_IDS[1],
      supplierName: suppliers[1],
      description: bills[3],
      amount: 260,
      dueDate: finDay(-15),
      status: 'paid',
    }),
  ];
}

export function finQuote(overrides: Partial<Quote> = {}): Quote {
  return {
    id: '3316',
    ownerId: '1',
    customerName: TEXT.en.clients[0],
    customerEmail: 'accounts@mediterranean-hospitality.example',
    status: 'sent',
    lines: [
      {
        description: TEXT.en.items[0],
        quantity: 1,
        unitPrice: 14250.5,
        taxRate: 0,
        total: 14250.5,
      },
    ],
    subtotal: 14250.5,
    tax: 0,
    discount: 0,
    total: 14250.5,
    validUntil: finDay(20),
    createdAt: stamp(-5),
    updatedAt: stamp(-5),
    ...overrides,
  };
}

export function finRecurringInvoice(overrides: Partial<RecurringInvoice> = {}): RecurringInvoice {
  return {
    id: '2207',
    ownerId: '1',
    templateInvoiceId: FIN_INVOICE_IDS[2],
    frequency: 'monthly',
    nextInvoiceDate: finDay(20),
    isActive: true,
    createdAt: stamp(-60),
    ...overrides,
  };
}

export function finBankAccount(overrides: Partial<BankAccount> = {}): BankAccount {
  return {
    id: FIN_BANK_ACCOUNT_IDS[0],
    name: TEXT.en.banks[0],
    bankName: TEXT.en.bankName,
    accountType: 'checking',
    lastFour: '4821',
    balance: 184310.65,
    currency: 'USD',
    isPrimary: true,
    createdAt: stamp(-300),
    ...overrides,
  };
}

/** A row of `GET /finance/bank-feeds`, which has no generated contract. Ids travel as numbers. */
export interface FinBankTransaction {
  id: number;
  owner_id: number;
  bank_account_id: number;
  amount_minor_units: number;
  currency: string;
  occurred_at: string;
  description: string;
  external_id: string;
  matched_expense_id: number | null;
  matched_invoice_id: number | null;
  created_at: string;
}

export function finBankTransaction(
  overrides: Partial<FinBankTransaction> = {}
): FinBankTransaction {
  return {
    id: 6604,
    owner_id: 1,
    bank_account_id: Number(FIN_BANK_ACCOUNT_IDS[0]),
    amount_minor_units: 9632075,
    currency: 'USD',
    occurred_at: stamp(-1),
    description: TEXT.en.feeds[0],
    external_id: 'feed-6604',
    matched_expense_id: null,
    matched_invoice_id: null,
    created_at: stamp(-1),
    ...overrides,
  };
}

export function finAccount(overrides: Partial<Account> = {}): Account {
  return {
    id: FIN_ACCOUNT_IDS[0],
    ownerId: '1',
    name: TEXT.en.accounts[0],
    code: '1010',
    type: 'asset',
    currency: 'USD',
    balance: 5000,
    currentBalance: 206451.05,
    isActive: true,
    createdAt: stamp(-300),
    ...overrides,
  };
}

/** Balances that agree with the default banks, invoices, bills and journal, so the sheet balances. */
export function finAccounts(language: MobileLanguage = 'en'): Account[] {
  const rows: [string, number][] = [
    ['asset', 206451.05],
    ['asset', 101840.57],
    ['liability', 105651.65],
    ['equity', 119069.22],
    ['revenue', 96320.75],
    ['expense', 12750],
  ];
  return rows.map(([type, currentBalance], index) =>
    finAccount({
      id: FIN_ACCOUNT_IDS[index],
      code: FIN_ACCOUNT_IDS[index],
      name: TEXT[language].accounts[index],
      type,
      currentBalance,
    })
  );
}

export function finJournalEntry(overrides: Partial<JournalEntry> = {}): JournalEntry {
  return {
    id: '1907',
    number: 'JE-1907',
    date: finDay(-8),
    description: TEXT.en.journal[0],
    status: 'posted',
    lines: [
      {
        accountId: FIN_ACCOUNT_IDS[5],
        accountName: TEXT.en.accounts[5],
        debit: 12750,
        credit: 0,
      },
      {
        accountId: FIN_ACCOUNT_IDS[2],
        accountName: TEXT.en.accounts[2],
        debit: 0,
        credit: 12750,
      },
    ],
    createdAt: stamp(-8),
    ...overrides,
  };
}

export function finTaxConfig(overrides: Partial<TaxConfig> = {}): TaxConfig {
  return {
    id: '71',
    ownerId: '1',
    name: TEXT.en.taxes[0],
    rate: 11,
    type: 'vat',
    isDefault: true,
    isActive: true,
    createdAt: stamp(-200),
    ...overrides,
  };
}

export function finCustomer(overrides: Partial<Customer> = {}): Customer {
  return {
    id: FIN_CUSTOMER_IDS[0],
    ownerId: '1',
    firstName: TEXT.en.customers[0][0],
    lastName: TEXT.en.customers[0][1],
    email: 'maria@mediterranean-hospitality.example',
    phone: '+961 70 000 201',
    isActive: true,
    createdAt: stamp(-90),
    ...overrides,
  };
}

export function finSupplier(overrides: Partial<Supplier> = {}): Supplier {
  return {
    id: FIN_SUPPLIER_IDS[0],
    ownerId: '1',
    name: TEXT.en.suppliers[0],
    email: 'orders@levant-coffee.example',
    phone: '+961 70 000 301',
    isActive: true,
    createdAt: stamp(-300),
    ...overrides,
  };
}

export function finPurchaseOrder(overrides: Partial<PurchaseOrder> = {}): PurchaseOrder {
  return {
    id: '1533',
    ownerId: '1',
    supplierId: FIN_SUPPLIER_IDS[0],
    poNumber: 'PO-2026-0133',
    status: 'received',
    subtotal: 6420.75,
    taxAmount: 0,
    total: 6420.75,
    receivedAt: stamp(-3),
    createdAt: stamp(-12),
    ...overrides,
  };
}

/** Adds amounts in cents, so a total never shows a float's rounding error. */
const sum = (amounts: (number | undefined)[]): number =>
  amounts.reduce<number>((cents, amount) => cents + Math.round((amount ?? 0) * 100), 0) / 100;

const today = finDay();
const inMonth = (day: string | undefined): boolean => day?.slice(0, 7) === today.slice(0, 7);
const sameCategory = (a: Expense, b: Expense): boolean => a.categoryId === b.categoryId;

type Rows = Pick<
  FinanceWorkspace,
  'invoices' | 'expenses' | 'categories' | 'bills' | 'bankAccounts' | 'accounts' | 'journalEntries'
>;

/** The statuses the server counts as owed. */
const owed = ({ invoices }: Rows): InvoiceSummary[] =>
  invoices.filter((row) => ['sent', 'viewed', 'partial', 'overdue'].includes(row.status ?? ''));
const paidThisMonth = ({ invoices }: Rows): InvoiceSummary[] =>
  invoices.filter((row) => row.status === 'paid' && inMonth(row.paidDate));
const spentThisMonth = ({ expenses }: Rows, status: string): Expense[] =>
  expenses.filter((row) => row.status === status && inMonth(row.expenseDate));

/**
 * Computed from the rows the way the server does: revenue is what paid invoices
 * came to, and spend is approved expenses only. The five months before the
 * stubbed one have no rows, so their figures are made up.
 */
function dashboard(rows: Rows): GetFinanceDashboardResponse {
  const revenue = sum(paidThisMonth(rows).map((row) => row.total));
  const spent = sum(spentThisMonth(rows, 'approved').map((row) => row.amount));
  const pending = rows.expenses.filter((row) => row.status === 'pending');
  const overdue = owed(rows).filter((row) => (row.dueDate ?? today) < today);
  const days = (from: string | undefined): number =>
    Math.round((Date.parse(today) - Date.parse(from ?? today)) / 86_400_000);
  const activity = [
    ...rows.expenses
      .filter((row) => row.status !== 'rejected')
      .map(({ id, description, amount, expenseDate, status }) => ({
        kind: 'expense',
        id,
        description,
        amount,
        date: expenseDate,
        status,
      })),
    ...rows.invoices
      .filter((row) => row.status === 'paid')
      .map(({ id, invoiceNumber, clientName, total, paidDate }) => ({
        kind: 'payment',
        id,
        description: `${invoiceNumber} · ${clientName}`,
        amount: total,
        date: paidDate,
        status: '',
      })),
  ];
  return {
    totalRevenueMtd: revenue,
    totalReceivable: sum(owed(rows).map((row) => row.amountDue)),
    overdueAmount: sum(overdue.map((row) => row.amountDue)),
    totalExpensesMtd: spent,
    netProfitMtd: sum([revenue, -spent]),
    pendingExpenses: sum(pending.map((row) => row.amount)),
    pendingExpenseCount: String(pending.length),
    monthly: [
      { month: '2025-10', revenue: 31200.5, expenses: 18940.2 },
      { month: '2025-11', revenue: 35480, expenses: 20110.75 },
      { month: '2025-12', revenue: 48210.3, expenses: 25600.4 },
      { month: '2026-01', revenue: 29870.9, expenses: 19480.1 },
      { month: '2026-02', revenue: 33640.25, expenses: 18220.6 },
      { month: today.slice(0, 7), revenue, expenses: spent },
    ],
    recentActivity: activity.sort((a, b) => (b.date ?? '').localeCompare(a.date ?? '')).slice(0, 8),
    overdueInvoices: overdue.map(({ id, invoiceNumber, clientName, amountDue, dueDate }) => ({
      id,
      invoiceNumber,
      clientName,
      amountDue,
      daysOverdue: String(days(dueDate)),
    })),
    overdueInvoiceCount: String(overdue.length),
  };
}

/** Computed from the rows like the dashboard. The server always sends no cost of goods. */
function profitAndLoss(rows: Rows): GetPLReportResponse {
  const revenue = sum(paidThisMonth(rows).map((row) => row.total));
  const approved = spentThisMonth(rows, 'approved');
  const pending = spentThisMonth(rows, 'pending');
  const spent = sum(approved.map((row) => row.amount));
  const netProfit = sum([revenue, -spent]);
  const firstOfCategory = approved.filter(
    (row, index) => approved.findIndex((other) => sameCategory(other, row)) === index
  );
  return {
    period: today.slice(0, 7),
    revenue,
    cogs: 0,
    grossProfit: revenue,
    operatingExpenses: spent,
    netProfit,
    marginPct: revenue > 0 ? (netProfit / revenue) * 100 : 0,
    expensesByCategory: firstOfCategory
      .map((row) => {
        const category = rows.categories.find(({ id }) => id === row.categoryId);
        return {
          categoryId: row.categoryId,
          name: category?.name ?? '',
          color: category?.color ?? '',
          amount: sum(approved.filter((other) => sameCategory(other, row)).map((e) => e.amount)),
        };
      })
      .sort((a, b) => b.amount - a.amount),
    pendingExpenses: sum(pending.map((row) => row.amount)),
    pendingExpenseCount: String(pending.length),
  };
}

/** The list rows hold no tax, so this takes every invoice to charge the default 11%. */
function taxReport(rows: Rows): GetTaxReportResponse {
  return {
    period: today.slice(0, 7),
    taxCollected: sum(paidThisMonth(rows).map((row) => ((row.total ?? 0) * 11) / 111)),
    taxOwed: sum(
      spentThisMonth(rows, 'approved')
        .filter((row) => row.isTaxDeductible)
        .map((row) => row.taxAmount)
    ),
  };
}

/** Lines come from the accounts, and what the period earned from the posted journal. */
function balanceSheet(rows: Rows): GetBalanceSheetResponse {
  const total = (type: string): number =>
    sum(rows.accounts.filter((row) => row.type === type).map((row) => row.currentBalance));
  const earning = rows.accounts
    .filter((row) => row.type === 'revenue' || row.type === 'expense')
    .map((row) => row.id);
  const netIncome = sum(
    rows.journalEntries
      .filter((entry) => entry.status === 'posted')
      .flatMap((entry) => entry.lines ?? [])
      .filter((line) => earning.includes(line.accountId))
      .map((line) => (line.credit ?? 0) - (line.debit ?? 0))
  );
  return {
    totalAssets: total('asset'),
    totalLiabilities: total('liability'),
    totalEquity: sum([total('equity'), netIncome]),
    cashBalance: sum(rows.bankAccounts.map((row) => row.balance)),
    accountsReceivable: sum(owed(rows).map((row) => row.amountDue)),
    accountsPayable: sum(
      rows.bills
        .filter((row) => row.status === 'pending' || row.status === 'overdue')
        .map((row) => row.amount)
    ),
    asOf: today,
    lines: rows.accounts
      .filter((row) => ['asset', 'liability', 'equity'].includes(row.type ?? ''))
      .map(({ id, code, name, type, currentBalance }) => ({
        accountId: id,
        code,
        name,
        type,
        amount: currentBalance,
      })),
    netIncome,
  };
}

/**
 * One entry per day of the stubbed month so far. Made up rather than taken from
 * the invoices and expenses, which would leave the chart almost empty.
 */
function cashFlowDays(): DailyCashFlow[] {
  return Array.from({ length: 11 }, (_, index) => {
    const inflow = 1200.5 + index * 310;
    const outflow = index % 3 === 0 ? 2100.25 : 480.75;
    return { date: finDay(index - 10), inflow, outflow, net: inflow - outflow };
  });
}

export interface FinanceWorkspaceOptions {
  language?: MobileLanguage;
  /** Passed to `stubMobileSession`. The owner with every app by default. */
  session?: Omit<NonNullable<Parameters<typeof stubMobileSession>[2]>, 'language'>;
  /** The page's clock starts here and keeps running. `null` leaves the real clock. */
  now?: string | Date | null;
  settings?: FinanceSettings;
  dashboard?: GetFinanceDashboardResponse;
  invoices?: InvoiceSummary[];
  /** Keyed by invoice id. An invoice without an entry opens with no lines and no payments. */
  invoiceDetails?: Record<string, { invoice: InvoiceDetail; payments: Payment[] }>;
  expenses?: Expense[];
  categories?: ExpenseCategory[];
  bills?: Bill[];
  quotes?: Quote[];
  recurringInvoices?: RecurringInvoice[];
  bankAccounts?: BankAccount[];
  bankTransactions?: FinBankTransaction[];
  accounts?: Account[];
  journalEntries?: JournalEntry[];
  taxConfigs?: TaxConfig[];
  taxReport?: GetTaxReportResponse;
  profitAndLoss?: GetPLReportResponse;
  balanceSheet?: GetBalanceSheetResponse;
  cashFlowDays?: DailyCashFlow[];
  /** From CRM, Operations, Work and HR, which the finance screens read too. */
  customers?: Customer[];
  contracts?: Contract[];
  suppliers?: Supplier[];
  purchaseOrders?: PurchaseOrder[];
  projects?: Project[];
  /** Approved billable hours with no invoice yet. */
  timeEntries?: TimeEntryPayload[];
}

/** The datasets the stubs answer with, after defaults: read ids and titles from here. */
export type FinanceWorkspace = Required<Omit<FinanceWorkspaceOptions, 'session' | 'now'>>;

const escapeForPattern = (path: string): string => path.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

/** Matches one API path exactly, with any query. `:id` stands for a numeric id. */
const api = (path: string): RegExp =>
  new RegExp(`localhost:9999${escapeForPattern(path).replace(/:id/g, '(\\d+)')}(\\?.*)?$`);

const onePage = { page: 1, pageSize: 200, hasMore: false };
const pagination = (total: number) => ({
  page: 1,
  limit: 100,
  total,
  totalPages: 1,
  hasNext: false,
  hasPrev: false,
});

function resolve(options: FinanceWorkspaceOptions): FinanceWorkspace {
  const language = options.language ?? 'en';
  const text = TEXT[language];
  const rows: Rows = {
    invoices: options.invoices ?? finInvoices(language),
    expenses: options.expenses ?? finExpenses(language),
    categories: options.categories ?? finCategories(language),
    bills: options.bills ?? finBills(language),
    bankAccounts: options.bankAccounts ?? [
      finBankAccount({ name: text.banks[0], bankName: text.bankName }),
      finBankAccount({
        id: FIN_BANK_ACCOUNT_IDS[1],
        name: text.banks[1],
        bankName: text.bankName,
        accountType: 'savings',
        lastFour: '0937',
        balance: 22140.4,
        isPrimary: false,
      }),
    ],
    accounts: options.accounts ?? finAccounts(language),
    journalEntries: options.journalEntries ?? [
      finJournalEntry({
        description: text.journal[0],
        lines: [
          { accountId: '6010', accountName: text.accounts[5], debit: 12750, credit: 0 },
          { accountId: '2010', accountName: text.accounts[2], debit: 0, credit: 12750 },
        ],
      }),
      finJournalEntry({
        id: '1921',
        number: 'JE-1921',
        date: finDay(-2),
        description: text.journal[1],
        lines: [
          { accountId: '1010', accountName: text.accounts[0], debit: 96320.75, credit: 0 },
          { accountId: '4010', accountName: text.accounts[4], debit: 0, credit: 96320.75 },
        ],
      }),
    ],
  };
  return {
    ...rows,
    language,
    settings: options.settings ?? {
      companyName: text.company,
      billingEmail: 'billing@two-shots.example',
      brandColor: '#10b981',
      invoicePrefix: 'INV',
      invoiceNotes: text.invoiceNotes,
      currency: 'USD',
      defaultTaxRate: 11,
      saved: true,
      updatedAt: stamp(-30),
    },
    dashboard: options.dashboard ?? dashboard(rows),
    invoiceDetails: options.invoiceDetails ?? {
      [FIN_INVOICE_ID]: { invoice: finInvoiceDetail(language), payments: [finPayment()] },
    },
    quotes: options.quotes ?? [
      finQuote({ customerName: text.clients[0] }),
      finQuote({
        id: '3329',
        customerName: text.clients[1],
        status: 'accepted',
        subtotal: 980.4,
        total: 980.4,
      }),
    ],
    recurringInvoices: options.recurringInvoices ?? [
      finRecurringInvoice(),
      finRecurringInvoice({
        id: '2219',
        templateInvoiceId: FIN_INVOICE_IDS[1],
        frequency: 'quarterly',
        nextInvoiceDate: finDay(51),
        isActive: false,
      }),
    ],
    bankTransactions: options.bankTransactions ?? [
      finBankTransaction({ description: text.feeds[0] }),
      finBankTransaction({
        id: 6617,
        amount_minor_units: 48235,
        description: text.feeds[1],
        external_id: 'feed-6617',
        occurred_at: stamp(-2),
      }),
      finBankTransaction({
        id: 6588,
        amount_minor_units: -8645,
        description: text.feeds[2],
        external_id: 'feed-6588',
        matched_expense_id: Number(FIN_EXPENSE_IDS[1]),
        occurred_at: stamp(-3),
      }),
    ],
    taxConfigs: options.taxConfigs ?? [
      finTaxConfig({ name: text.taxes[0] }),
      finTaxConfig({ id: '78', name: text.taxes[1], rate: 0, isDefault: false }),
    ],
    taxReport: options.taxReport ?? taxReport(rows),
    profitAndLoss: options.profitAndLoss ?? profitAndLoss(rows),
    balanceSheet: options.balanceSheet ?? balanceSheet(rows),
    cashFlowDays: options.cashFlowDays ?? cashFlowDays(),
    customers:
      options.customers ??
      text.customers.map(([firstName, lastName], index) =>
        finCustomer({
          id: FIN_CUSTOMER_IDS[index],
          firstName,
          lastName,
          email: `customer${index + 1}@example.com`,
          phone: `+961 70 000 20${index + 1}`,
        })
      ),
    contracts: options.contracts ?? [
      {
        id: '4406',
        plan: text.plan,
        mrr: '640.50',
        value: '640.50',
        billing: 'monthly',
        seats: 1,
        customerId: FIN_CUSTOMER_IDS[1],
        signedAt: stamp(-20),
        signedByName: text.customers[1].join(' '),
      },
    ],
    suppliers:
      options.suppliers ??
      text.suppliers.map((name, index) =>
        finSupplier({ id: FIN_SUPPLIER_IDS[index], name, phone: `+961 70 000 30${index + 1}` })
      ),
    purchaseOrders: options.purchaseOrders ?? [finPurchaseOrder()],
    projects: options.projects ?? [
      {
        id: FIN_PROJECT_ID,
        ownerId: '1',
        name: text.project,
        color: '#64C5B9',
        status: 'active',
        visibility: 'public',
        isPersonal: false,
        createdAt: stamp(-30),
        updatedAt: stamp(-1),
      },
    ],
    timeEntries: options.timeEntries ?? [
      {
        id: '9713',
        ownerId: '1',
        employeeId: '117',
        projectId: FIN_PROJECT_ID,
        date: finDay(-3),
        durationMinutes: 150,
        description: text.timeEntry,
        isBillable: true,
        status: 'approved',
        source: 'manual',
      },
    ],
  };
}

/**
 * Signs in through `stubMobileSession` and answers every read the Finance
 * layout and its screens make. Report totals are computed from the rows, also
 * from overridden ones; past months, the daily cash flow and the balances of
 * accounts and banks are fixed figures. Call before `page.goto`. Only reads are answered, so a write nobody stubbed still fails
 * as a TEST_LEAK. A later `page.route` for the same URL wins over these.
 */
export async function stubFinanceWorkspace(
  page: Page,
  context: BrowserContext,
  options: FinanceWorkspaceOptions = {}
): Promise<FinanceWorkspace> {
  const data = resolve(options);
  const { language } = data;
  await stubMobileSession(page, context, { ...options.session, language });
  if (options.now !== null) await page.clock.install({ time: options.now ?? FIN_NOW });

  const read = async (
    path: string,
    answer: (url: URL, id: string) => object | null
  ): Promise<void> => {
    const pattern = api(path);
    await page.route(pattern, (route: Route) => {
      if (route.request().method() !== 'GET') return route.fallback();
      const url = new URL(route.request().url());
      const json = answer(url, pattern.exec(url.href)?.[1] ?? '');
      return json
        ? route.fulfill({ json })
        : route.fulfill({ status: 404, json: { error: 'not_found' } });
    });
  };
  const inStatus = <T extends { status?: string }>(rows: T[], url: URL): T[] => {
    const status = url.searchParams.get('status');
    return status ? rows.filter((row) => row.status === status) : rows;
  };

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
  await read('/finance/settings/v1/settings', () => encodeFinanceSettings(data.settings));
  await read('/finance/dashboard/v1/dashboard', () =>
    encodeGetFinanceDashboardResponse(data.dashboard)
  );

  // Money in.
  await read('/finance/invoices/v1/invoices', (url) =>
    encodeListInvoicesResponse({ invoices: inStatus(data.invoices, url), ...onePage })
  );
  await read('/finance/invoices/v1/invoices/:id', (_url, id) => {
    const summary = data.invoices.find((row) => row.id === id);
    const detail = data.invoiceDetails[id];
    if (detail) return encodeGetInvoiceResponse(detail);
    return summary ? encodeGetInvoiceResponse({ invoice: summary, payments: [] }) : null;
  });
  await read('/finance/recurring-invoice/v1/recurring-invoices', () =>
    encodeListRecurringInvoicesResponse({ recurringInvoices: data.recurringInvoices, ...onePage })
  );
  await read('/finance/quote/v1/quotes', () =>
    encodeListQuotesResponse({ quotes: data.quotes, ...onePage })
  );

  // Money out.
  await read('/finance/expenses/v1/expenses', (url) => {
    const supplier = url.searchParams.get('supplier_id');
    const expenses = data.expenses.filter((row) => !supplier || row.supplierId === supplier);
    return encodeListExpensesResponse({ expenses, ...onePage });
  });
  await read('/finance/expenses/v1/expenses/:id', (_url, id) => {
    const expense = data.expenses.find((row) => row.id === id);
    return expense ? encodeGetExpenseResponse({ expense }) : null;
  });
  await read('/finance/expenses/v1/categories', () =>
    encodeListExpenseCategoriesResponse({ categories: data.categories })
  );
  await read('/finance/bill/v1/bills', (url) =>
    encodeListBillsResponse({ bills: inStatus(data.bills, url), ...onePage })
  );

  // Bank.
  await read('/finance/bank-account/v1/bank-accounts', () =>
    encodeListBankAccountsResponse({
      accounts: data.bankAccounts,
      pagination: pagination(data.bankAccounts.length),
    })
  );
  await read('/finance/bank-feeds', (url) => {
    const account = url.searchParams.get('bank_account_id') ?? url.searchParams.get('account_id');
    const transactions = data.bankTransactions.filter(
      (row) => !account || String(row.bank_account_id) === account
    );
    return { transactions, total: transactions.length, limit: 20, offset: 0 };
  });

  // Books and reports.
  await read('/finance/account/v1/accounts', () =>
    encodeListAccountsResponse({ accounts: data.accounts, ...onePage })
  );
  await read('/finance/journal/v1/entries', () =>
    encodeListJournalEntriesResponse({
      entries: data.journalEntries,
      pagination: pagination(data.journalEntries.length),
    })
  );
  await read('/finance/report/v1/tax-config', () =>
    encodeListTaxConfigResponse({ configs: data.taxConfigs })
  );
  await read('/finance/report/v1/tax', () => encodeGetTaxReportResponse(data.taxReport));
  await read('/finance/report/v1/pl', () => encodeGetPLReportResponse(data.profitAndLoss));
  await read('/finance/statement/v1/balance-sheet', () =>
    encodeGetBalanceSheetResponse(data.balanceSheet)
  );
  await read('/finance/statement/v1/cash-flow/daily', () =>
    encodeGetDailyCashFlowResponse({
      inflows: sum(data.cashFlowDays.map((day) => day.inflow)),
      outflows: sum(data.cashFlowDays.map((day) => day.outflow)),
      net: sum(data.cashFlowDays.map((day) => day.net)),
      days: data.cashFlowDays,
    })
  );

  // Read from the other apps.
  await read('/crm/customer/v1/customers', () =>
    encodeListCustomersResponse({
      customers: data.customers,
      total: String(data.customers.length),
      page: '1',
      pageSize: '100',
    })
  );
  await read('/crm/sales/v1/contracts', () =>
    encodeListContractsResponse({
      contracts: data.contracts,
      total: data.contracts.length,
      limit: 50,
      offset: 0,
    })
  );
  await read('/erp/supplier/v1/suppliers', () =>
    encodeListSuppliersResponse({ suppliers: data.suppliers, ...onePage })
  );
  await read('/erp/purchase-order/v1/purchase-orders', (url) =>
    encodeListPurchaseOrdersResponse({
      purchaseOrders: inStatus(data.purchaseOrders, url),
      ...onePage,
    })
  );
  await read('/flow/project/v2/projects', () =>
    encodeListProjectsResponse({
      projects: data.projects,
      pagination: pagination(data.projects.length),
    })
  );
  const timeEntries = () =>
    encodeListTimeEntriesResponse({
      entries: data.timeEntries,
      total: data.timeEntries.length,
      limit: 200,
      offset: 0,
    });
  await read('/hr/time-entry/v1/time-entries', timeEntries);
  await read('/hr/time-entries', timeEntries);

  return data;
}
