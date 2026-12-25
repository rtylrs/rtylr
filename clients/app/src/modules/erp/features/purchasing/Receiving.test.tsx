import React from 'react';
import { act, fireEvent, render, screen, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi, beforeAll } from 'vitest';
import Receiving from './Receiving';
import { initTestI18n } from '../../shared/testing/i18n';

const mocks = vi.hoisted(() => ({
  products: [] as Array<{ id: string; name: string; sku?: string }>,
  warehouses: [] as Array<{ id: string; name: string; isActive?: boolean }>,
  warehousesLoading: false,
  settings: undefined as { defaultWarehouseId: number } | undefined,
  usePurchaseOrders: vi.fn(),
  usePurchaseOrder: vi.fn(),
  updateStatus: vi.fn(),
  navigate: vi.fn(),
  search: {} as { order?: string },
  toastSuccess: vi.fn(),
  toastError: vi.fn(),
}));

// i18next is deliberately not mocked. An identity `t` makes an assertion and
// the component agree on a key, so neither notices the key never resolves
// (rtylr#1269). The real locale files mean the copy below also proves the lookup.

vi.mock('@voxire/components', () => ({
  HelmetContainer: () => null,
}));

vi.mock('motion/react', () => ({
  motion: {
    div: ({ children }: { children?: React.ReactNode }) => <div>{children}</div>,
  },
}));

vi.mock('@tanstack/react-router', () => ({
  useNavigate: () => mocks.navigate,
  useSearch: () => mocks.search,
}));

vi.mock('./usePurchaseOrders', () => ({
  usePurchaseOrders: mocks.usePurchaseOrders,
  // The real query always has a refetch; most tests below only describe the data.
  usePurchaseOrder: (id?: string) => ({
    refetch: vi.fn().mockResolvedValue({ data: undefined }),
    ...mocks.usePurchaseOrder(id),
  }),
  useUpdatePurchaseOrderStatus: () => ({ mutate: mocks.updateStatus, isPending: false }),
}));

vi.mock('../suppliers/useSuppliers', () => ({
  useSuppliers: () => ({ data: { suppliers: [] } }),
}));

vi.mock('../products/useProducts', () => ({
  useAllProducts: () => ({ data: mocks.products }),
}));

vi.mock('../warehouses/useWarehouses', () => ({
  useWarehouses: () =>
    mocks.warehousesLoading
      ? { data: undefined, isLoading: true }
      : { data: mocks.warehouses, isLoading: false },
}));

vi.mock('../../shared/hooks/queries/useErpSettings', () => ({
  useErpSettings: () => ({ data: mocks.settings }),
}));

vi.mock('sonner', () => ({
  toast: { success: mocks.toastSuccess, error: mocks.toastError },
}));

const openOrder = {
  id: 'po1',
  supplierId: 's1',
  status: 'sent',
  items: [],
  expectedDelivery: '2026-01-01',
};

function showOpenOrder(): void {
  mocks.usePurchaseOrders.mockReturnValue({
    data: { purchaseOrders: [openOrder] },
    isLoading: false,
  });
}

beforeAll(async () => {
  await initTestI18n('en');
});

describe('Receiving empty state', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.usePurchaseOrders.mockReturnValue({
      data: { purchaseOrders: [] },
      isLoading: false,
    });
    mocks.usePurchaseOrder.mockReturnValue({ data: null, isLoading: false, isError: false });
  });

  it('shows the illustration and empty copy, and navigates to purchasing on CTA click', () => {
    render(<Receiving />);

    const title = screen.getByText('No open orders to receive');
    expect(title).toBeInTheDocument();
    expect(screen.getByText('All orders have been received')).toBeInTheDocument();

    const emptyState = title.parentElement as HTMLElement;
    fireEvent.click(within(emptyState).getByRole('button', { name: 'Go to Purchase Orders' }));

    expect(mocks.navigate).toHaveBeenCalledWith({ to: '/erp/purchasing' });
  });

  it('does not show the empty state when there are open orders', () => {
    showOpenOrder();

    render(<Receiving />);

    expect(screen.queryByText('No open orders to receive')).not.toBeInTheDocument();
  });
});

describe('Receiving line items', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.products = [];
    showOpenOrder();
    mocks.usePurchaseOrder.mockReturnValue({ data: null, isLoading: true, isError: false });
  });

  it('blocks submit while the order detail is still loading', () => {
    render(<Receiving />);
    fireEvent.click(screen.getByRole('button', { name: /PO-po1/ }));

    const markReceived = screen.getByRole('button', { name: 'Mark Received' });
    expect(markReceived).toBeDisabled();

    fireEvent.click(markReceived);
    expect(mocks.updateStatus).not.toHaveBeenCalled();
  });

  it('disables submit when the detail has no line items', () => {
    mocks.usePurchaseOrder.mockReturnValue({
      data: { id: 'po1', items: [] },
      isLoading: false,
      isError: false,
    });

    render(<Receiving />);
    fireEvent.click(screen.getByRole('button', { name: /PO-po1/ }));

    expect(screen.getByText('No line items available to receive')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Mark Received' })).toBeDisabled();
    expect(mocks.updateStatus).not.toHaveBeenCalled();
  });

  it('submits the loaded line items and closes the panel only after success', () => {
    mocks.usePurchaseOrder.mockReturnValue({
      data: {
        id: 'po1',
        items: [
          { id: 'i1', productId: 'p1', quantityOrdered: 5 },
          { id: 'i2', productId: 'p2', quantityOrdered: 4, quantityReceived: 4 },
        ],
      },
      isLoading: false,
      isError: false,
    });

    render(<Receiving />);
    fireEvent.click(screen.getByRole('button', { name: /PO-po1/ }));

    expect(screen.getByText('Product #p1')).toBeInTheDocument();
    expect(screen.getByText('Product #p2')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'Mark Received' }));

    expect(mocks.updateStatus).toHaveBeenCalledTimes(1);
    const [request, handlers] = mocks.updateStatus.mock.calls[0];
    expect(request).toEqual({
      id: 'po1',
      body: {
        status: 'received',
        items: [
          { id: 'i1', quantityOrdered: 5, quantityReceived: 5 },
          { id: 'i2', quantityOrdered: 4, quantityReceived: 4 },
        ],
      },
    });
    // The panel must not claim success before the API confirms it.
    expect(mocks.toastSuccess).not.toHaveBeenCalled();
    expect(screen.getByRole('button', { name: 'Mark Received' })).toBeInTheDocument();

    act(() => handlers.onSuccess());
    expect(mocks.toastSuccess).toHaveBeenCalledWith('Receipt completed, all items received');
    expect(screen.queryByRole('button', { name: 'Mark Received' })).not.toBeInTheDocument();
  });

  it('keeps the receipt open and reports failure when the update fails', () => {
    mocks.usePurchaseOrder.mockReturnValue({
      data: { id: 'po1', items: [{ id: 'i1', productId: 'p1', quantityOrdered: 5 }] },
      isLoading: false,
      isError: false,
    });

    render(<Receiving />);
    fireEvent.click(screen.getByRole('button', { name: /PO-po1/ }));
    fireEvent.click(screen.getByRole('button', { name: 'Mark Received' }));

    const [, handlers] = mocks.updateStatus.mock.calls[0];
    act(() => handlers.onError(new Error('network')));

    expect(mocks.toastSuccess).not.toHaveBeenCalled();
    expect(mocks.toastError).toHaveBeenCalledWith('Failed to update receipt status');
    expect(screen.getByRole('button', { name: 'Mark Received' })).toBeInTheDocument();
  });
});

describe('Receiving a later delivery', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.products = [{ id: 'p1', name: 'Arabica beans', sku: 'ARB-1' }];
    mocks.usePurchaseOrders.mockReturnValue({
      data: { purchaseOrders: [{ ...openOrder, status: 'partial', poNumber: 'ACME-9' }] },
      isLoading: false,
    });
    mocks.usePurchaseOrder.mockReturnValue({
      data: {
        id: 'po1',
        items: [{ id: 'i1', productId: 'p1', quantityOrdered: 10, quantityReceived: 4 }],
      },
      isLoading: false,
      isError: false,
    });
  });

  it('names products from the catalog and labels the order by its PO number', () => {
    render(<Receiving />);
    fireEvent.click(screen.getByRole('button', { name: /ACME-9/ }));

    expect(screen.getByText('Receive items for ACME-9')).toBeInTheDocument();
    expect(screen.getByText('Arabica beans')).toBeInTheDocument();
    expect(screen.getByText(/ARB-1/)).toBeInTheDocument();
  });

  it('cannot lower a line below what earlier deliveries already received', () => {
    render(<Receiving />);
    fireEvent.click(screen.getByRole('button', { name: /ACME-9/ }));

    const decrease = screen.getByRole('button', {
      name: 'Decrease received quantity for Arabica beans',
    });
    expect(decrease).toBeDisabled();
    fireEvent.click(
      screen.getByRole('button', { name: 'Increase received quantity for Arabica beans' })
    );
    expect(decrease).not.toBeDisabled();
    fireEvent.click(decrease);
    fireEvent.click(decrease);

    fireEvent.click(screen.getByRole('button', { name: 'Mark Received' }));
    const [request] = mocks.updateStatus.mock.calls[0];
    expect(request.body.items).toEqual([{ id: 'i1', quantityOrdered: 10, quantityReceived: 4 }]);
  });

  it('shows the server reason when a receipt is rejected', () => {
    render(<Receiving />);
    fireEvent.click(screen.getByRole('button', { name: /ACME-9/ }));
    fireEvent.click(screen.getByRole('button', { name: 'Mark Received' }));

    const [, handlers] = mocks.updateStatus.mock.calls[0];
    act(() =>
      handlers.onError({ body: JSON.stringify({ message: 'invalid received quantity: item 1' }) })
    );
    expect(mocks.toastError).toHaveBeenCalledWith('invalid received quantity: item 1');
  });
});

describe('Receiving into a warehouse', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.products = [];
    showOpenOrder();
    mocks.usePurchaseOrder.mockReturnValue({
      data: { id: 'po1', items: [{ id: 'i1', productId: 'p1', quantityOrdered: 2 }] },
      isLoading: false,
      isError: false,
    });
  });

  afterEach(() => {
    mocks.warehouses = [];
    mocks.settings = undefined;
    mocks.warehousesLoading = false;
  });

  const openReceipt = (): void => {
    render(<Receiving />);
    fireEvent.click(screen.getByRole('button', { name: /PO-po1/ }));
  };
  const sentWarehouse = (): unknown => mocks.updateStatus.mock.calls[0]?.[0]?.body?.warehouseId;

  it('starts on the ERP Settings default warehouse and sends it', () => {
    mocks.warehouses = [
      { id: '1', name: 'Main' },
      { id: '2', name: 'Back store' },
    ];
    mocks.settings = { defaultWarehouseId: 2 };
    openReceipt();

    expect(screen.getByLabelText('Receive into')).toHaveValue('2');
    fireEvent.click(screen.getByRole('button', { name: 'Mark Received' }));
    expect(sentWarehouse()).toBe('2');
  });

  it('sends the warehouse the receiver picks instead of the default', () => {
    mocks.warehouses = [
      { id: '1', name: 'Main' },
      { id: '2', name: 'Back store' },
    ];
    mocks.settings = { defaultWarehouseId: 2 };
    openReceipt();

    fireEvent.change(screen.getByLabelText('Receive into'), { target: { value: '1' } });
    fireEvent.click(screen.getByRole('button', { name: 'Mark Received' }));
    expect(sentWarehouse()).toBe('1');
  });

  it('makes the receiver choose when several warehouses have no usable default', () => {
    mocks.warehouses = [
      { id: '1', name: 'Main' },
      { id: '2', name: 'Back store' },
      { id: '3', name: 'Closed', isActive: false },
    ];
    mocks.settings = { defaultWarehouseId: 3 };
    openReceipt();

    expect(screen.queryByRole('option', { name: 'Closed' })).not.toBeInTheDocument();
    expect(screen.getByText('Choose the warehouse this delivery goes into')).toBeInTheDocument();
    const markReceived = screen.getByRole('button', { name: 'Mark Received' });
    expect(markReceived).toBeDisabled();

    fireEvent.change(screen.getByLabelText('Receive into'), { target: { value: '2' } });
    expect(markReceived).toBeEnabled();
    fireEvent.click(markReceived);
    expect(sentWarehouse()).toBe('2');
  });

  it('waits for the warehouse list before receiving', () => {
    mocks.warehousesLoading = true;
    openReceipt();

    const markReceived = screen.getByRole('button', { name: 'Mark Received' });
    expect(markReceived).toBeDisabled();
    fireEvent.click(markReceived);
    expect(mocks.updateStatus).not.toHaveBeenCalled();
  });

  it('shows no picker and sends no warehouse for a business without warehouses', () => {
    openReceipt();

    expect(screen.queryByLabelText('Receive into')).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Mark Received' }));
    expect(mocks.updateStatus).toHaveBeenCalledTimes(1);
    expect(sentWarehouse()).toBeUndefined();
  });
});

describe('Receiving from the order page', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.products = [{ id: 'p1', name: 'Arabica beans', sku: 'ARB-1' }];
    mocks.warehouses = [];
    mocks.settings = undefined;
    // The linked order need not be on the first page of open orders.
    mocks.usePurchaseOrders.mockReturnValue({ data: { purchaseOrders: [] }, isLoading: false });
  });

  afterEach(() => {
    mocks.search = {};
  });

  it('opens on the order the link names, and goes back to it once received', () => {
    mocks.search = { order: 'po7' };
    mocks.usePurchaseOrder.mockReturnValue({
      data: {
        id: 'po7',
        status: 'approved',
        poNumber: 'ACME-7',
        items: [{ id: 'i1', productId: 'p1', quantityOrdered: 3 }],
      },
      isLoading: false,
      isError: false,
    });

    render(<Receiving />);
    expect(screen.getByText('Receive items for ACME-7')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Mark Received' }));

    const [request, handlers] = mocks.updateStatus.mock.calls[0];
    expect(request).toMatchObject({ id: 'po7', body: { status: 'received' } });
    act(() => handlers.onSuccess());
    expect(mocks.navigate).toHaveBeenCalledWith({
      to: '/erp/purchasing/$id',
      params: { id: 'po7' },
      replace: true,
    });
  });

  it('sends nothing for a linked order it cannot load, such as one of another business', () => {
    mocks.search = { order: '999' };
    mocks.usePurchaseOrder.mockReturnValue({ data: undefined, isLoading: false, isError: true });

    render(<Receiving />);
    expect(screen.getByText('Failed to load order items')).toBeInTheDocument();
    const submit = screen.getByRole('button', { name: 'Mark Received' });
    expect(submit).toBeDisabled();
    fireEvent.click(submit);
    expect(mocks.updateStatus).not.toHaveBeenCalled();
  });

  const linkedDetail = (received?: number, isFetching = false) => ({
    data: {
      id: 'po7',
      status: 'partial',
      items: [{ id: 'i1', productId: 'p1', quantityOrdered: 3, quantityReceived: received }],
    },
    isLoading: false,
    isError: false,
    isFetching,
  });
  const decrease = () =>
    screen.getByRole('button', { name: 'Decrease received quantity for Arabica beans' });

  it('counts again from the server after a failed receipt, so a retry can succeed', async () => {
    mocks.search = { order: 'po7' };
    const refetch = vi.fn();
    mocks.usePurchaseOrder.mockReturnValue({ ...linkedDetail(undefined), refetch });

    render(<Receiving />);
    expect(decrease()).toBeEnabled();
    fireEvent.click(screen.getByRole('button', { name: 'Mark Received' }));
    const [, handlers] = mocks.updateStatus.mock.calls[0];

    // Meanwhile a till delivery received all three.
    refetch.mockResolvedValue({ data: linkedDetail(3).data });
    await act(async () => handlers.onError(new Error('item 1 cannot decrease')));
    expect(refetch).toHaveBeenCalled();
    expect(decrease()).toBeDisabled();
    expect(mocks.navigate).not.toHaveBeenCalled();
  });

  it('keeps the quantities entered when a failure changed nothing on the server', async () => {
    mocks.search = { order: 'po7' };
    const refetch = vi.fn().mockResolvedValue({ data: linkedDetail(undefined).data });
    mocks.usePurchaseOrder.mockReturnValue({ ...linkedDetail(undefined), refetch });

    render(<Receiving />);
    fireEvent.click(decrease());
    fireEvent.click(screen.getByRole('button', { name: 'Mark Received' }));
    const [, handlers] = mocks.updateStatus.mock.calls[0];
    await act(async () => handlers.onError(new Error('network')));
    expect(refetch).toHaveBeenCalled();

    fireEvent.click(screen.getByRole('button', { name: 'Mark Received' }));
    const [retry] = mocks.updateStatus.mock.calls[1];
    expect(retry.body.items).toEqual([{ id: 'i1', quantityOrdered: 3, quantityReceived: 2 }]);
  });

  it('waits for a fresh copy of the order before showing or sending its lines', () => {
    mocks.search = { order: 'po7' };
    // A copy cached by the order page, while the fresh one loads.
    mocks.usePurchaseOrder.mockReturnValue(linkedDetail(undefined, true));

    const { rerender } = render(<Receiving />);
    expect(screen.queryByText('Arabica beans')).not.toBeInTheDocument();
    const submit = screen.getByRole('button', { name: 'Mark Received' });
    expect(submit).toBeDisabled();
    fireEvent.click(submit);
    expect(mocks.updateStatus).not.toHaveBeenCalled();

    // The fresh copy says one has arrived since.
    mocks.usePurchaseOrder.mockReturnValue(linkedDetail(1));
    rerender(<Receiving />);
    expect(screen.getByText('Arabica beans')).toBeInTheDocument();
    expect(decrease()).toBeDisabled();
    fireEvent.click(screen.getByRole('button', { name: 'Mark Received' }));
    const [request] = mocks.updateStatus.mock.calls[0];
    expect(request.body.items).toEqual([{ id: 'i1', quantityOrdered: 3, quantityReceived: 1 }]);
  });

  it('says why, without a form, when the linked order is not waiting for goods', () => {
    mocks.search = { order: 'po8' };
    mocks.usePurchaseOrder.mockReturnValue({
      data: {
        id: 'po8',
        status: 'received',
        items: [{ id: 'i1', productId: 'p1', quantityOrdered: 3, quantityReceived: 3 }],
      },
      isLoading: false,
      isError: false,
    });

    render(<Receiving />);
    expect(screen.getByRole('alert')).toHaveTextContent(
      'This order is not waiting for goods, so it cannot be received.'
    );
    expect(screen.queryByText('Arabica beans')).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Mark Received' })).toBeDisabled();

    fireEvent.click(screen.getByRole('button', { name: 'Close receiving details' }));
    expect(mocks.navigate).toHaveBeenCalledWith({
      to: '/erp/purchasing/$id',
      params: { id: 'po8' },
      replace: true,
    });
    expect(mocks.updateStatus).not.toHaveBeenCalled();
  });
});
