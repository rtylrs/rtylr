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
  createOrder: vi.fn(),
  suppliers: [] as Array<{ id: string; name: string }>,
  navigate: vi.fn(),
  productsFailed: false,
  products: [] as Array<{ id: string; name: string }>,
  toastSuccess: vi.fn(),
  toastError: vi.fn(),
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

beforeAll(async () => {
  await initTestI18n('en');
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
    const picker = screen.getAllByRole('combobox')[1];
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

describe('New Purchase Order lines', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.createOrder.mockResolvedValue({ purchaseOrderId: '9' });
    mocks.effectiveAccess = createEffectiveAccess('erp', { isOwner: true });
    mocks.productsFailed = false;
    mocks.suppliers = [{ id: '7', name: 'Beirut Roasters' }];
    mocks.products = [
      { id: '40', name: 'Beans' },
      { id: '41', name: 'Milk' },
    ];
    render(<Purchasing />);
    fireEvent.click(screen.getByRole('button', { name: 'New Order' }));
    fireEvent.change(screen.getAllByRole('combobox')[0], { target: { value: '7' } });
    fireEvent.change(screen.getByPlaceholderText('PO number*'), { target: { value: 'PO-1' } });
  });

  const row = (index: number) => within(screen.getAllByTestId('purchase-order-line-fields')[index]);
  const fill = (index: number, product: string, quantity: string, cost: string): void => {
    fireEvent.change(row(index).getByLabelText('Product'), { target: { value: product } });
    fireEvent.change(row(index).getByLabelText('Qty'), { target: { value: quantity } });
    fireEvent.change(row(index).getByLabelText('Cost'), { target: { value: cost } });
  };
  const add = () => fireEvent.click(screen.getByRole('button', { name: '+ Add item' }));
  const submit = () => fireEvent.click(screen.getByRole('button', { name: 'Create draft' }));

  it.each([
    ['product', ['', '2', '1'], 'Product', 'Choose a product.'],
    ['quantity', ['41', '', '1'], 'Qty', 'Enter a quantity above 0.'],
    ['quantity of 0', ['41', '0', '1'], 'Qty', 'Enter a quantity above 0.'],
    ['large enough quantity', ['41', '0.0004', '1'], 'Qty', 'Enter a quantity of at least 0.001.'],
  ])(
    'does not send an order with a line that has no %s, and says so',
    async (_name, [product, quantity, cost], label, message) => {
      fill(0, '40', '3', '5');
      add();
      fill(1, product, quantity, cost);
      submit();

      await waitFor(() => expect(row(1).getByLabelText(label)).toHaveFocus());
      expect(mocks.createOrder).not.toHaveBeenCalled();
      expect(row(1).getByLabelText(label)).toBeInvalid();
      expect(row(1).getByLabelText(label)).toHaveAccessibleDescription(message);
      expect(row(0).getByLabelText('Qty')).not.toBeInvalid();
      expect(screen.getByRole('alert')).toHaveTextContent('Not saved yet.');
    }
  );

  it('drops a message once its field is filled, and keeps the others', () => {
    fill(0, '', '', '4');
    submit();
    expect(screen.getByText('Choose a product.')).toBeInTheDocument();

    fireEvent.change(row(0).getByLabelText('Product'), { target: { value: '40' } });
    expect(screen.queryByText('Choose a product.')).toBeNull();
    expect(row(0).getByLabelText('Qty')).toHaveAccessibleDescription('Enter a quantity above 0.');
  });

  it('keeps a message with its line when the line above is removed', () => {
    fill(0, '40', '3', '5');
    add();
    fill(1, '41', '', '1');
    submit();
    fireEvent.click(row(0).getByRole('button', { name: 'Remove item' }));
    expect(row(0).getByLabelText('Qty')).toHaveAccessibleDescription('Enter a quantity above 0.');
  });

  it('asks about a blank cost, and sends 0 once the person chose it', async () => {
    fill(0, '40', '3', '');
    add();
    fill(1, '41', '2', '1.25');
    submit();

    await waitFor(() => expect(row(0).getByLabelText('Cost')).toHaveFocus());
    expect(mocks.createOrder).not.toHaveBeenCalled();
    expect(row(0).getByLabelText('Cost')).toHaveAccessibleDescription(
      'No cost entered. Enter a cost, or use 0.'
    );
    // Trying again is not an answer.
    submit();
    expect(mocks.createOrder).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole('button', { name: 'Use 0 for blank costs' }));
    expect(row(0).getByLabelText('Cost')).toHaveValue('0');
    expect(row(1).getByLabelText('Cost')).toHaveValue('1.25');
    expect(screen.queryByRole('alert')).toBeNull();
    expect(screen.getByRole('button', { name: 'Create draft' })).toHaveFocus();
    submit();
    await waitFor(() => expect(mocks.createOrder).toHaveBeenCalledTimes(1));
    expect(mocks.createOrder.mock.calls[0][0].items).toEqual([
      { productId: '40', quantityOrdered: 3, unitCost: 0 },
      { productId: '41', quantityOrdered: 2, unitCost: 1.25 },
    ]);
  });

  it('sends a complete order at once, without the line nobody used', async () => {
    fill(0, '40', '3', '0');
    add();
    submit();

    await waitFor(() => expect(mocks.createOrder).toHaveBeenCalledTimes(1));
    expect(mocks.createOrder).toHaveBeenCalledWith({
      supplierId: '7',
      poNumber: 'PO-1',
      taxAmount: 0,
      expectedDelivery: expect.any(String),
      notes: '',
      items: [{ productId: '40', quantityOrdered: 3, unitCost: 0 }],
    });
  });
});
