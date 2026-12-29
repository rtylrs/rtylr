import React from 'react';
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const flag = vi.hoisted(() => ({ onAccount: false }));

const createOrder = vi.hoisted(() => vi.fn());
const processPayment = vi.hoisted(() => vi.fn());
const navigate = vi.hoisted(() => vi.fn());
const toastMock = vi.hoisted(() => ({
  success: vi.fn(),
  error: vi.fn(),
  warning: vi.fn(),
}));

const cart = vi.hoisted(() => ({
  items: [
    {
      id: 'line-1',
      lineId: 'line-1',
      productId: 10,
      name: 'House Espresso',
      unitPrice: 14,
      price: 14,
      quantity: 1,
      modifiers: [],
      discountPct: 0,
      discountAmount: 0,
      taxRate: 0,
      status: 'pending',
    },
  ] as Array<Record<string, unknown>>,
  subtotal: (): number => 14,
  taxTotal: (): number => 0,
  discountTotal: (): number => 0,
  total: (): number => 14,
  tipAmount: 0,
  clearCart: vi.fn(),
  newOrder: vi.fn(),
  removeItem: vi.fn(),
  customerId: null as number | null,
  customerName: null as string | null,
  orderType: 'takeaway',
  tableId: null as number | null,
  notes: '',
  kitchenNotes: '',
  serverOrderId: null as number | null,
  orderNumber: null as string | null,
  setServerOrderId: vi.fn(),
}));

const getCurrentSession = vi.hoisted(() => vi.fn());
vi.mock('@voxire/api', async original => ({
  ...(await original<typeof import('@voxire/api')>()),
  createOneKitClient: (client: { name?: string }) =>
    client.name === 'SessionServiceClient' ? { getCurrentSession } :
    client.name === 'OrderPaymentServiceClient'
      ? { processPayment }
      : { createOrder },
}));

vi.mock('@voxire/config', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/config')>()),
  useFeatureFlag: () => flag.onAccount,
}));
vi.mock('react-router-dom', () => ({ useNavigate: () => navigate }));
vi.mock('sonner', () => ({ toast: toastMock }));
vi.mock('../../layouts/POSLayout', () => ({
  default: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));
vi.mock('motion/react', () => ({
  motion: new Proxy(
    {},
    {
      get: (_t, tag: string) =>
        ({ children, ...rest }: Record<string, unknown>) => {
          const Tag = tag as keyof React.JSX.IntrinsicElements;
          return React.createElement(Tag, rest, children as React.ReactNode);
        },
    },
  ),
}));
vi.mock('qrcode', () => ({ default: { toCanvas: vi.fn(() => Promise.resolve()) } }));
vi.mock('./paymentHardware', () => ({
  printReceiptAndOpenDrawer: vi.fn(),
  openDrawer: vi.fn(),
}));
vi.mock('../loyalty/loyaltyWorkflow', () => ({
  earnPointsAfterPayment: vi.fn(() => Promise.resolve(null)),
}));
vi.mock('../orders/orderCompatWorkflow', () => ({
  buildOrderCompatPayload: vi.fn(),
  buildResumeOrderPayload: vi.fn(),
  createOrderCompat: vi.fn(),
  requiresCompatOrder: () => false,
  persistResumedOrder: vi.fn(() => Promise.resolve()),
}));
vi.mock('../../shared/stores/cartStore', () => ({
  useCartStore: Object.assign((selector: (s: typeof cart) => unknown) => selector(cart), {
    getState: () => cart,
  }),
}));
vi.mock('../../shared/stores/settingsStore', () => ({
  useSettingsStore: (selector: (s: unknown) => unknown) =>
    selector({
      printer: { cashDrawerKick: false },
      business: { name: 'Cafe A' },
      features: { tables: false, cashDrawer: false, giftCards: true },
    }),
}));
vi.mock('../../shared/stores/receiptsStore', () => ({
  useReceiptsStore: (selector: (s: unknown) => unknown) => selector({ add: vi.fn() }),
}));

import { openTradeDrawer, resetTradeDrawer } from '../cash-drop/tradeFixture';
vi.mock('../close-session/sessionCash', () => ({ fetchSessionCash: async () => undefined }));
beforeEach(() => {
  resetTradeDrawer();
  openTradeDrawer();
  getCurrentSession.mockReset().mockResolvedValue({ hasOpenSession: true, session: { id: '10', locationId: '1' } });
  cart.serverOrderId = null;
  cart.setServerOrderId.mockImplementation((id: number) => { cart.serverOrderId = id; });
  cart.newOrder.mockImplementation(() => { cart.serverOrderId = null; });
});
afterEach(() => { cleanup(); resetTradeDrawer(); });

import Payment from './index';
import { switchLanguage } from '../../test/i18n';
import { useTillCurrencyStore } from '../../shared/stores/tillCurrencyStore';

function methodRow(): HTMLElement {
  const row = screen.getByRole('button', { name: 'Cash' }).parentElement;
  if (!row) throw new Error('the Cash button has no row');
  return row;
}

describe('Payment method row layout', () => {
  afterEach(() => {
    cleanup();
    vi.clearAllMocks();
  });

  it('keeps the wrapping row on a gift card till while on account is off', () => {
    flag.onAccount = false;
    render(<Payment />);
    expect(screen.getByRole('button', { name: 'Gift Card' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'On account' })).toBeNull();
    expect(methodRow().className).toBe('flex flex-wrap gap-2');
    expect(screen.getByRole('button', { name: 'Cash' }).className).toContain('min-w-[5.5rem]');
  });

  it('sets the methods two by two once on account is offered', () => {
    flag.onAccount = true;
    render(<Payment />);
    expect(screen.getByRole('button', { name: 'On account' })).toBeTruthy();
    expect(methodRow().className).toBe('grid grid-cols-2 gap-2');
  });
});

describe('cash typed in a way the till cannot read', () => {
  beforeEach(() => {
    flag.onAccount = false;
    useTillCurrencyStore.setState({
      currencies: [{ code: 'USD', minorUnits: 2, rate: '1' }, { code: 'LBP', minorUnits: 2, rate: '89500' }],
      drawerCurrency: 'USD',
      refresh: vi.fn(async () => undefined),
    });
  });
  afterEach(async () => {
    cleanup();
    await switchLanguage('en');
    useTillCurrencyStore.setState({ currencies: [], drawerCurrency: null });
  });

  it.each([
    ['en', 'The LBP amount cannot be read. Type it without commas or spaces, such as 100000 or 8.50.'],
    ['ar', 'تعذّرت قراءة المبلغ بـ LBP. اكتبه دون فواصل أو مسافات، مثل 100000 أو 8.50.'],
    ['fr', 'Le montant en LBP est illisible. Saisissez-le sans virgule ni espace, par exemple 100000 ou 8.50.'],
  ] as const)('stops the sale and names the row (%s)', async (language, message) => {
    render(<Payment />);
    fireEvent.click(screen.getByRole('button', { name: 'Cash' }));
    fireEvent.change(screen.getByLabelText('Amount in USD'), { target: { value: '14' } });
    const charge = screen.getByRole('button', { name: /^Confirm Payment/ }) as HTMLButtonElement;
    expect(charge.disabled).toBe(false);
    fireEvent.click(screen.getByRole('button', { name: 'Add another currency' }));
    const lira = screen.getByLabelText('Amount in LBP');
    fireEvent.change(lira, { target: { value: '100,000' } });

    expect(charge.disabled).toBe(true);
    expect(lira.getAttribute('aria-invalid')).toBe('true');
    expect(screen.getByLabelText('Amount in USD').getAttribute('aria-invalid')).toBeNull();
    await switchLanguage(language);
    const said = await screen.findByText((text) => text.replace(/[\u2068\u2069]/g, '') === message);
    expect(said).toBeTruthy();

    await switchLanguage('en');
    fireEvent.change(lira, { target: { value: '100000' } });
    expect(charge.disabled).toBe(false);
  });

  it.each([
    ['en', 'This business no longer takes LBP. Clear that amount or pick another currency.'],
    ['ar', 'لم يعد هذا النشاط التجاري يقبل LBP. امسح ذلك المبلغ أو اختر عملة أخرى.'],
    ['fr', 'Cette entreprise n’accepte plus LBP. Effacez ce montant ou choisissez une autre devise.'],
  ] as const)('names the row whose currency was switched off (%s)', async (language, message) => {
    useTillCurrencyStore.setState((s) => ({ currencies: [...s.currencies, { code: 'EUR', minorUnits: 2, rate: '0.9' }] }));
    render(<Payment />);
    fireEvent.click(screen.getByRole('button', { name: 'Cash' }));
    fireEvent.change(screen.getByLabelText('Amount in USD'), { target: { value: '14' } });
    fireEvent.click(screen.getByRole('button', { name: 'Add another currency' }));
    fireEvent.change(screen.getByLabelText('Amount in LBP'), { target: { value: '5000' } });
    act(() => useTillCurrencyStore.setState((s) => ({ currencies: s.currencies.filter((c) => c.code !== 'LBP') })));

    expect((screen.getByRole('button', { name: /^Confirm Payment/ }) as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getByLabelText('Amount in LBP').getAttribute('aria-invalid')).toBe('true');
    await switchLanguage(language);
    expect(await screen.findByText((text) => text.replace(/[\u2068\u2069]/g, '') === message)).toBeTruthy();
  });

  it('shows a cash amount as the till reads it, once it holds a point', () => {
    render(<Payment />);
    fireEvent.click(screen.getByRole('button', { name: 'Cash' }));
    fireEvent.click(screen.getByRole('button', { name: 'Add another currency' }));
    const lira = screen.getByLabelText('Amount in LBP');
    const shown = () => document.getElementById(lira.getAttribute('aria-describedby') ?? '');
    for (const [typed, text] of [['100.000', '= 100 LBP'], ['100000', ''], ['100,000', ''], ['1000000.5', '= 1 000 000.5 LBP']]) {
      fireEvent.change(lira, { target: { value: typed } });
      expect(shown()?.getAttribute('role')).toBe('status');
      expect(shown()?.textContent?.replace(/\u00a0/g, ' ')).toBe(text);
    }
  });
});
