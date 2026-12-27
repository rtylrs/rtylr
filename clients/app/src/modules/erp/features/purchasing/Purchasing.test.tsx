import React from 'react';
import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { initTestI18n } from '../../shared/testing/i18n';
import { createEffectiveAccess } from '../../../../../test/effectiveAccess';

// i18next is deliberately not mocked. An identity `t` makes an assertion and
// the component agree on a key, so neither notices the key never resolves
// (rtylr#1269). The real locale files mean the copy below also proves the lookup.

const mocks = vi.hoisted(() => ({
  effectiveAccess: undefined as unknown,
  approveMutate: vi.fn(),
  navigate: vi.fn(),
  productsFailed: false,
  products: [] as Array<{ id: string; name: string }>,
  toastSuccess: vi.fn(),
  toastError: vi.fn(),
  suppliers: [] as Array<{ id: string; name: string }>,
  createOrder: vi.fn(),
  currencyChoice: false,
  exchangeRates: vi.fn(),
}));

const sentOrder = {
  id: 'po1',
  supplierId: 's1',
  poNumber: 'ACME-77',
  status: 'sent',
  total: 100,
  items: [],
  expectedDelivery: '2026-01-01',
};

vi.mock('@voxire/components', () => ({
  HelmetContainer: () => null,
}));

vi.mock('@tanstack/react-router', () => ({
  Link: ({
    children,
    to,
    params,
    ...props
  }: React.PropsWithChildren<
    { to: string; params?: { id: string } } & Record<string, unknown>
  >) => (
    <a href={params ? to.replace('$id', params.id) : to} {...props}>
      {children}
    </a>
  ),
  useNavigate: () => mocks.navigate,
}));

vi.mock('motion/react', () => ({
  motion: {
    div: ({ children, ...props }: React.PropsWithChildren<Record<string, unknown>>) => (
      <div {...props}>{children}</div>
    ),
  },
}));

vi.mock('../../../../shared/stores/userStore', () => ({
  useUserStore: Object.assign(
    (
      select: (state: { user: { effectiveAccess: unknown }; effectiveAccess: unknown }) => unknown
    ) =>
      select({
        user: { effectiveAccess: mocks.effectiveAccess },
        effectiveAccess: mocks.effectiveAccess,
      }),
    {
      getState: () => ({
        user: { effectiveAccess: mocks.effectiveAccess },
        effectiveAccess: mocks.effectiveAccess,
      }),
    }
  ),
}));

vi.mock('./usePurchaseOrders', () => ({
  usePurchaseOrders: () => ({
    data: { purchaseOrders: [sentOrder], hasMore: false },
    isLoading: false,
  }),
  useAllPurchaseOrders: () => ({ data: [sentOrder], isLoading: false }),
  useApprovePurchaseOrder: () => ({ mutate: mocks.approveMutate, isPending: false }),
  useUpdatePurchaseOrderStatus: () => ({ mutate: vi.fn(), isPending: false }),
  useCreatePurchaseOrder: () => ({
    mutate: vi.fn(),
    mutateAsync: mocks.createOrder,
    isPending: false,
  }),
  fetchAllPurchaseOrders: vi.fn().mockResolvedValue([]),
}));

vi.mock('../../../../shared/hooks/queries/useCurrencies', () => ({
  useExchangeRates: mocks.exchangeRates,
}));

vi.mock('@voxire/config', async (importOriginal) => {
  const original = await importOriginal<typeof import('@voxire/config')>();
  return {
    ...original,
    useFeatureFlag: (flag: string) =>
      flag === original.FLAG_KEYS.APP_ERP_PURCHASE_CURRENCY && mocks.currencyChoice,
  };
});

vi.mock('../suppliers/useSuppliers', () => ({
  useSuppliers: () => ({ data: { suppliers: mocks.suppliers } }),
}));

vi.mock('../products/useProducts', () => ({
  useAllProducts: () => ({ data: mocks.products, isError: mocks.productsFailed }),
}));

vi.mock('sonner', () => ({
  toast: { success: mocks.toastSuccess, error: mocks.toastError },
}));

vi.mock('../../shared/components/PrintPOButton', () => ({ default: () => null }));
vi.mock('../../shared/components/ExportButton', () => ({ default: () => null }));
vi.mock('../../shared/components/PaginationControls', () => ({ default: () => null }));

import Purchasing from './Purchasing';
import { useSettings } from '../../shared/lib/settingsStore';

const loadedRates = {
  data: { baseCurrency: 'LBP', rates: [{ code: 'USD', rate: '0.0000111' }, { code: 'EUR' }] },
  isLoading: false,
};

beforeAll(async () => {
  await initTestI18n('en');
});

beforeEach(() => {
  mocks.currencyChoice = false;
  mocks.suppliers = [];
  mocks.exchangeRates.mockReturnValue({ data: undefined, isLoading: false });
});

describe('Purchasing approval gating', () => {
  beforeEach(() => {
    mocks.effectiveAccess = createEffectiveAccess('erp', { permissions: ['erp:purchasing:view'] });
  });

  it('hides the Approve action for an operator', () => {
    render(<Purchasing />);

    expect(screen.queryByRole('button', { name: 'Approve' })).not.toBeInTheDocument();
  });

  it('hides the Approve action for staff', () => {
    mocks.effectiveAccess = createEffectiveAccess('erp', { permissions: ['erp:purchasing:view'] });
    render(<Purchasing />);

    expect(screen.queryByRole('button', { name: 'Approve' })).not.toBeInTheDocument();
  });

  it('shows the Approve action for admin', () => {
    mocks.effectiveAccess = createEffectiveAccess('erp', { isAdmin: true });
    render(<Purchasing />);

    expect(screen.getByRole('button', { name: 'Approve' })).toBeInTheDocument();
  });

  it('shows the Approve action for owner', () => {
    mocks.effectiveAccess = createEffectiveAccess('erp', { isOwner: true });
    render(<Purchasing />);

    expect(screen.getByRole('button', { name: 'Approve' })).toBeInTheDocument();
  });
});

describe('Purchasing list and form', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.effectiveAccess = createEffectiveAccess('erp', { isAdmin: true });
    mocks.products = [];
    mocks.productsFailed = false;
    useSettings.getState().setCurrency('USD');
  });

  it('shows the business PO number, translated status and business currency', () => {
    useSettings.getState().setCurrency('EUR');
    render(<Purchasing />);

    expect(screen.getByText('ACME-77')).toBeInTheDocument();
    expect(screen.getByText('€100.00')).toBeInTheDocument();
    expect(screen.queryByText('$100.00')).not.toBeInTheDocument();
    expect(screen.getAllByText('Sent').length).toBeGreaterThan(0);
  });

  it('links to the missing supplier and product setup before ordering', () => {
    render(<Purchasing />);
    fireEvent.click(screen.getByRole('button', { name: 'New Order' }));
    const hint = within(screen.getByRole('status'));
    expect(hint.getByRole('link', { name: /Add a supplier/ })).toHaveAttribute(
      'href',
      '/erp/suppliers'
    );
    expect(hint.getByRole('link', { name: /Add a product/ })).toHaveAttribute(
      'href',
      '/erp/inventory'
    );
  });

  it('distinguishes a failed catalog query from missing products', () => {
    mocks.productsFailed = true;
    render(<Purchasing />);
    fireEvent.click(screen.getByRole('button', { name: 'New Order' }));
    expect(screen.getByRole('status')).toHaveTextContent('Could not load suppliers or products');
    expect(screen.queryByText(/Add a product in Inventory/)).toBeNull();
  });

  it('offers every catalog product in the line-item picker, not just the first page', () => {
    mocks.products = Array.from({ length: 75 }, (_, i) => ({ id: `p${i}`, name: `Product ${i}` }));
    render(<Purchasing />);

    fireEvent.click(screen.getByRole('button', { name: 'New Order' }));
    const picker = screen.getByRole('combobox', { name: 'Product' });
    expect(within(picker).getByRole('option', { name: 'Product 74' })).toBeInTheDocument();
    expect(within(picker).getAllByRole('option')).toHaveLength(76);
  });

  it('links each PO number to its detail page', () => {
    render(<Purchasing />);

    const link = screen.getByRole('link', { name: 'Open purchase order ACME-77' });
    expect(link).toHaveAttribute('href', '/erp/purchasing/po1');
    expect(link).toHaveTextContent('ACME-77');
  });

  it('opens the detail page from a row click but not from its action buttons', () => {
    render(<Purchasing />);

    fireEvent.click(screen.getByRole('button', { name: 'Approve' }));
    expect(mocks.navigate).not.toHaveBeenCalled();

    fireEvent.click(screen.getByText('Supplier #s1'));
    expect(mocks.navigate).toHaveBeenCalledWith({
      to: '/erp/purchasing/$id',
      params: { id: 'po1' },
    });
  });

  it('names the order by its PO number when approval succeeds', () => {
    render(<Purchasing />);
    fireEvent.click(screen.getByRole('button', { name: 'Approve' }));

    const [id, handlers] = mocks.approveMutate.mock.calls[0];
    expect(id).toBe('po1');
    handlers.onSuccess();
    expect(mocks.toastSuccess).toHaveBeenCalledWith('ACME-77 approved');
  });
});

describe('Purchasing order currency', () => {
  const currencyPicker = () => screen.queryByRole('combobox', { name: 'Order currency' });
  const createButton = () => screen.getByRole('button', { name: 'Create draft' });

  const fillOrder = (): void => {
    fireEvent.click(screen.getByRole('button', { name: 'New Order' }));
    fireEvent.change(screen.getAllByRole('combobox')[0], { target: { value: 's1' } });
    fireEvent.change(screen.getByPlaceholderText(/PO number/), { target: { value: 'TEA-42' } });
    fireEvent.change(screen.getByRole('combobox', { name: 'Product' }), {
      target: { value: 'p1' },
    });
    fireEvent.change(screen.getByLabelText('Qty'), { target: { value: '2' } });
  };

  beforeEach(() => {
    vi.clearAllMocks();
    mocks.effectiveAccess = createEffectiveAccess('erp', { isAdmin: true });
    mocks.suppliers = [{ id: 's1', name: 'Global Grains Co.' }];
    mocks.products = [{ id: 'p1', name: 'Tea' }];
    mocks.createOrder.mockResolvedValue({});
    mocks.currencyChoice = true;
    mocks.exchangeRates.mockReturnValue(loadedRates);
    useSettings.getState().setCurrency('USD');
  });

  it('shows no picker, loads no rates and sends no currency while the flag is off', async () => {
    mocks.currencyChoice = false;
    mocks.exchangeRates.mockReturnValue({ data: undefined, isLoading: false });
    render(<Purchasing />);
    fillOrder();

    expect(currencyPicker()).toBeNull();
    expect(screen.queryByRole('alert')).toBeNull();
    expect(mocks.exchangeRates).toHaveBeenLastCalledWith(false);
    fireEvent.click(createButton());
    await waitFor(() => expect(mocks.createOrder).toHaveBeenCalledTimes(1));
    expect(mocks.createOrder.mock.calls[0][0]).not.toHaveProperty('currency');
  });

  it('preselects the business currency and sends the chosen one', async () => {
    render(<Purchasing />);
    fillOrder();

    expect(currencyPicker()).toHaveValue('LBP');
    fireEvent.change(currencyPicker()!, { target: { value: 'USD' } });
    fireEvent.click(createButton());
    await waitFor(() =>
      expect(mocks.createOrder).toHaveBeenCalledWith(expect.objectContaining({ currency: 'USD' }))
    );
  });

  it('blocks an order in a currency without a rate', () => {
    render(<Purchasing />);
    fillOrder();

    fireEvent.change(currencyPicker()!, { target: { value: 'EUR' } });
    expect(screen.getByRole('alert')).toHaveTextContent('Exchange rate unavailable');
    expect(createButton()).toBeDisabled();
    fireEvent.change(currencyPicker()!, { target: { value: 'LBP' } });
    expect(screen.queryByRole('alert')).toBeNull();
    expect(createButton()).toBeEnabled();
  });

  it('keeps Create blocked and guesses no currency until the business currency loads', () => {
    mocks.exchangeRates.mockReturnValue({ data: undefined, isLoading: true });
    const { rerender } = render(<Purchasing />);
    fillOrder();

    expect(currencyPicker()).toHaveValue('');
    expect(currencyPicker()).toHaveTextContent('Loading...');
    expect(createButton()).toBeDisabled();
    expect(screen.queryByRole('alert')).toBeNull();

    mocks.exchangeRates.mockReturnValue(loadedRates);
    rerender(<Purchasing />);
    expect(currencyPicker()).toHaveValue('LBP');
    expect(createButton()).toBeEnabled();
  });

  it('says the business currency could not load and keeps Create blocked', () => {
    mocks.exchangeRates.mockReturnValue({ data: undefined, isLoading: false, isError: true });
    render(<Purchasing />);
    fillOrder();

    expect(screen.getByRole('alert')).toHaveTextContent('Could not load the business currency');
    expect(currencyPicker()).toHaveValue('');
    expect(createButton()).toBeDisabled();
    fireEvent.click(createButton());
    expect(mocks.createOrder).not.toHaveBeenCalled();
  });
});
