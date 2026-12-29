import React from 'react';
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import {
  createMemoryHistory,
  createRootRoute,
  createRouter,
  Outlet,
  RouterProvider,
} from '@tanstack/react-router';
import type {
  GetPurchaseOrderHistoryResponse,
  GetPurchaseOrderResponse,
  PurchaseOrder,
} from '@voxire/voxie/erp/purchase_order/v1/types';
import { initTestI18n } from '../../shared/testing/i18n';
import { createEffectiveAccess } from '../../../../../test/effectiveAccess';
import { useSettings } from '../../shared/lib/settingsStore';

// The real ERP routes, list, detail page and query hooks run here. Only the
// generated transport, the supplier and product lookups and the ERP layout
// chrome are replaced.

const mocks = vi.hoisted(() => ({
  effectiveAccess: undefined as unknown,
  orders: [] as PurchaseOrder[],
  details: new Map<string, GetPurchaseOrderResponse | number>(),
  histories: new Map<string, GetPurchaseOrderHistoryResponse | number>(),
  getPurchaseOrder: vi.fn(),
  replaceItems: vi.fn(),
}));

vi.mock('@voxire/voxie/erp/purchase_order/v1/client', async (importOriginal) => {
  const original =
    await importOriginal<typeof import('@voxire/voxie/erp/purchase_order/v1/client')>();
  class FakePurchaseOrderServiceClient {
    listPurchaseOrders() {
      return Promise.resolve({
        purchaseOrders: mocks.orders,
        hasMore: false,
        page: 1,
        pageSize: 50,
      });
    }
    getPurchaseOrder(request: { id: string }) {
      mocks.getPurchaseOrder(request);
      const detail = mocks.details.get(request.id);
      if (typeof detail === 'number' || detail === undefined) {
        return Promise.reject(
          new original.ApiError(detail ?? 404, JSON.stringify({ message: 'failed' }))
        );
      }
      return Promise.resolve(detail);
    }
    replacePurchaseOrderItems(request: unknown) {
      return mocks.replaceItems(request);
    }
    getPurchaseOrderHistory(request: { id: string }) {
      const history = mocks.histories.get(request.id) ?? { events: [] };
      if (typeof history === 'number') {
        return Promise.reject(
          new original.ApiError(history, JSON.stringify({ message: 'failed' }))
        );
      }
      return Promise.resolve(history);
    }
    approvePurchaseOrder() {
      return Promise.resolve({ message: 'ok' });
    }
    updatePurchaseOrderStatus() {
      return Promise.resolve({ message: 'ok' });
    }
    createPurchaseOrder() {
      return Promise.resolve({ purchaseOrderId: '1', message: 'ok' });
    }
  }
  return { ...original, PurchaseOrderServiceClient: FakePurchaseOrderServiceClient };
});

vi.mock('@voxire/config', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/config')>()),
  AppFlagGuard: ({ children }: React.PropsWithChildren) => <>{children}</>,
}));
vi.mock('../../shared/components/TrialBanner', () => ({ default: () => null }));
vi.mock('../../shared/components/ErpSettingsLoader', () => ({ default: () => null }));
vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));

vi.mock('../../../../shared/stores/userStore', () => {
  const state = () => ({
    user: { effectiveAccess: mocks.effectiveAccess },
    effectiveAccess: mocks.effectiveAccess,
  });
  return {
    useUserStore: Object.assign(
      (select: (value: ReturnType<typeof state>) => unknown) => select(state()),
      { getState: state }
    ),
  };
});

vi.mock('../suppliers/useSuppliers', () => ({
  useSuppliers: () => ({ data: { suppliers: [{ id: '7', name: 'Beirut Roasters' }] } }),
}));

vi.mock('../products/useProducts', () => ({
  useAllProducts: () => ({
    data: [
      { id: '40', name: 'Arabica beans' },
      { id: '41', name: 'Oat milk' },
    ],
  }),
}));

import { createErpRoutes } from '../../routes';

const partialOrder: PurchaseOrder = {
  id: '101',
  supplierId: '7',
  poNumber: 'PO-JR-1119-01',
  status: 'partial',
  subtotal: 12.5,
  taxAmount: 1.25,
  total: 13.75,
  expectedDelivery: '2026-11-20',
  receivedAt: '2026-11-21T08:30:00Z',
  notes: 'Use the back door',
  createdBy: '503',
  createdAt: '2026-11-19T10:00:00Z',
  updatedAt: '2026-11-21T08:30:00Z',
  items: [
    {
      id: '11',
      purchaseOrderId: '101',
      productId: '40',
      quantityOrdered: 2.5,
      quantityReceived: 1,
      unitCost: 4,
      totalCost: 10,
    },
    {
      id: '12',
      purchaseOrderId: '101',
      productId: '41',
      quantityOrdered: 1,
      unitCost: 2.5,
      totalCost: 2.5,
    },
  ],
};

const draftOrder: PurchaseOrder = {
  id: '103',
  supplierId: '7',
  poNumber: 'PO-JR-1121-03',
  status: 'draft',
  subtotal: 10,
  total: 10,
  createdBy: '503',
  createdAt: '2026-11-21T10:00:00Z',
  items: [
    {
      id: '31',
      purchaseOrderId: '103',
      productId: '40',
      quantityOrdered: 2,
      unitCost: 5,
      totalCost: 10,
    },
  ],
};

const sentOrder: PurchaseOrder = {
  id: '102',
  supplierId: '7',
  poNumber: 'PO-JR-1120-02',
  status: 'sent',
  total: 0,
  createdBy: '999',
  createdAt: '0001-01-01T00:00:00Z',
  items: [],
};

async function openAt(url: string) {
  const rootRoute = createRootRoute({ component: () => <Outlet /> });
  const router = createRouter({
    routeTree: rootRoute.addChildren([createErpRoutes(rootRoute)]),
    history: createMemoryHistory({ initialEntries: [url] }),
  });
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retryDelay: 0 } },
  });
  render(
    <QueryClientProvider client={queryClient}>
      <RouterProvider router={router} />
    </QueryClientProvider>
  );
  await router.load();
  return router;
}

beforeAll(async () => {
  await initTestI18n('en');
});

beforeEach(() => {
  mocks.effectiveAccess = createEffectiveAccess('erp', { permissions: ['erp:purchasing:view'] });
  mocks.orders = [partialOrder, sentOrder];
  mocks.details = new Map<string, GetPurchaseOrderResponse | number>([
    [
      '101',
      {
        purchaseOrder: partialOrder,
        createdByName: 'Karim Aoun',
        destinationLocationName: 'Jounieh Roastery',
      },
    ],
    ['102', { purchaseOrder: sentOrder }],
    ['103', { purchaseOrder: draftOrder }],
  ]);
  mocks.histories = new Map();
  mocks.getPurchaseOrder.mockClear();
  mocks.replaceItems.mockReset();
  mocks.replaceItems.mockResolvedValue({ message: 'ok' });
  useSettings.getState().setCurrency('EUR');
});

afterEach(() => {
  useSettings.getState().setCurrency('USD');
});

describe('Purchase order detail', () => {
  it('opens the order with its lines when the PO number is clicked', async () => {
    const router = await openAt('/erp/purchasing');

    fireEvent.click(
      await screen.findByRole(
        'link',
        { name: 'Open purchase order PO-JR-1119-01' },
        { timeout: 20_000 }
      )
    );

    expect(
      await screen.findByRole('heading', { level: 2, name: 'PO-JR-1119-01' }, { timeout: 20_000 })
    ).toBeVisible();
    expect(router.state.location.pathname).toBe('/erp/purchasing/101');

    const lines = await screen.findAllByTestId('purchase-order-line');
    expect(lines).toHaveLength(2);
    const first = within(lines[0]);
    expect(first.getByText('Arabica beans')).toBeInTheDocument();
    expect(first.getByText('2.5')).toBeInTheDocument();
    expect(first.getByText('1')).toBeInTheDocument();
    expect(first.getByText('€4.00')).toBeInTheDocument();
    expect(first.getByText('€10.00')).toBeInTheDocument();
    const second = within(lines[1]);
    expect(second.getByText('Oat milk')).toBeInTheDocument();
    expect(second.getByText('0')).toBeInTheDocument();
    expect(second.getAllByText('€2.50')).toHaveLength(2);

    expect(screen.getByText('Beirut Roasters')).toBeInTheDocument();
    expect(screen.getByText('Jounieh Roastery')).toBeInTheDocument();
    expect(screen.getByText('Karim Aoun')).toBeInTheDocument();
    expect(screen.getByText('Partial')).toBeInTheDocument();
    expect(screen.getByText('Nov 20, 2026')).toBeInTheDocument();
    expect(screen.getByText('€12.50')).toBeInTheDocument();
    expect(screen.getByText('€1.25')).toBeInTheDocument();
    expect(screen.getByText('€13.75')).toBeInTheDocument();
    expect(screen.getByText('Use the back door')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Print' })).toBeInTheDocument();

    fireEvent.click(screen.getByRole('link', { name: 'Back to purchase orders' }));
    await waitFor(() => expect(router.state.location.pathname).toBe('/erp/purchasing'));
  });

  it('opens the order when the row is clicked away from its controls', async () => {
    const router = await openAt('/erp/purchasing');
    await screen.findByRole(
      'link',
      { name: 'Open purchase order PO-JR-1120-02' },
      { timeout: 20_000 }
    );

    const rows = screen.getAllByTestId('purchase-order-row');
    fireEvent.click(within(rows[1]).getByText('Beirut Roasters'));

    await waitFor(() => expect(router.state.location.pathname).toBe('/erp/purchasing/102'));
    expect(
      await screen.findByRole('heading', { level: 2, name: 'PO-JR-1120-02' }, { timeout: 20_000 })
    ).toBeVisible();
  });

  it('shows the empty and unknown states of an order without lines, creator name or location', async () => {
    await openAt('/erp/purchasing/102');

    expect(
      await screen.findByText('This order has no lines.', {}, { timeout: 20_000 })
    ).toBeVisible();
    expect(screen.getByText('Former team member')).toBeInTheDocument();
    expect(screen.getByText('No location')).toBeInTheDocument();
    expect(screen.getAllByText('Not set').length).toBeGreaterThan(0);
  });

  it('offers only the list actions the member may take', async () => {
    await openAt('/erp/purchasing/102');
    await screen.findByRole('heading', { level: 2, name: 'PO-JR-1120-02' }, { timeout: 20_000 });
    expect(screen.queryByRole('button', { name: 'Approve' })).not.toBeInTheDocument();
  });

  it('lets an admin approve a sent order from the detail page', async () => {
    mocks.effectiveAccess = createEffectiveAccess('erp', { isAdmin: true });
    await openAt('/erp/purchasing/102');

    expect(
      await screen.findByRole('button', { name: 'Approve' }, { timeout: 20_000 })
    ).toBeVisible();
    expect(screen.queryByRole('button', { name: 'Send' })).not.toBeInTheDocument();
  });

  it('says the order was not found for a deep link the business cannot read', async () => {
    await openAt('/erp/purchasing/555');

    expect(
      await screen.findByText('Purchase order not found', {}, { timeout: 20_000 })
    ).toBeVisible();
    expect(mocks.getPurchaseOrder).toHaveBeenCalledTimes(1);
    expect(screen.getAllByRole('link', { name: 'Back to purchase orders' }).length).toBe(1);
  });

  it('shows a load error with a retry that recovers', async () => {
    mocks.details.set('101', 500);
    await openAt('/erp/purchasing/101');

    const retry = await screen.findByRole('button', { name: 'Try again' }, { timeout: 20_000 });
    expect(screen.getByText('Could not load this purchase order')).toBeVisible();

    mocks.details.set('101', { purchaseOrder: partialOrder });
    fireEvent.click(retry);
    expect(
      await screen.findByRole('heading', { level: 2, name: 'PO-JR-1119-01' }, { timeout: 20_000 })
    ).toBeVisible();
  });
});

describe('Purchase order history', () => {
  const history: GetPurchaseOrderHistoryResponse = {
    events: [
      {
        kind: 'created',
        hasActor: true,
        actorName: 'Karim Aoun',
        occurredAt: '2026-11-19T10:00:00Z',
      },
      {
        kind: 'edited',
        hasActor: true,
        actorName: 'Karim Aoun',
        occurredAt: '2026-11-19T10:02:00Z',
      },
      { kind: 'sent', hasActor: true, actorName: 'Karim Aoun', occurredAt: '2026-11-19T10:05:00Z' },
      {
        kind: 'approved',
        hasActor: true,
        actorName: 'Rana Haddad',
        occurredAt: '2026-11-19T11:00:00Z',
      },
      { kind: 'partially_received', hasActor: true, occurredAt: '2026-11-21T08:30:00Z' },
      { kind: 'received', hasActor: false, occurredAt: '2026-11-22T09:00:00Z' },
      {
        kind: 'notes_changed',
        hasActor: true,
        actorName: 'Karim Aoun',
        occurredAt: '2026-11-22T10:00:00Z',
      },
    ],
  };

  afterEach(async () => {
    await initTestI18n('en');
  });

  it('says who created, sent, approved and received the order, oldest first', async () => {
    mocks.histories.set('101', history);
    await openAt('/erp/purchasing/101');

    const section = within(
      await screen.findByRole('region', { name: 'History' }, { timeout: 5000 })
    );
    const events = await section.findAllByTestId('purchase-order-event');
    expect(events.map((event) => event.firstElementChild?.textContent)).toEqual([
      'Created by \u2068Karim Aoun\u2069',
      'Lines edited by \u2068Karim Aoun\u2069',
      'Sent to the supplier by \u2068Karim Aoun\u2069',
      'Approved by \u2068Rana Haddad\u2069',
      'Partly received by Former team member',
      'Received',
      'Updated by \u2068Karim Aoun\u2069',
    ]);
    expect(events[0].querySelector('time')?.getAttribute('datetime')).toBe('2026-11-19T10:00:00Z');
  });

  it('says when nothing is recorded', async () => {
    await openAt('/erp/purchasing/102');
    expect(
      await screen.findByText('No history recorded for this order yet.', {}, { timeout: 5000 })
    ).toBeVisible();
  });

  it('keeps the order on screen when the history fails, with a retry that recovers', async () => {
    mocks.histories.set('101', 500);
    await openAt('/erp/purchasing/101');

    expect(
      await screen.findByText('Could not load the order history.', {}, { timeout: 5000 })
    ).toBeVisible();
    expect(screen.getByRole('heading', { level: 2, name: 'PO-JR-1119-01' })).toBeVisible();
    expect(screen.queryByText('No history recorded for this order yet.')).not.toBeInTheDocument();

    mocks.histories.set('101', history);
    fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
    expect(await screen.findAllByTestId('purchase-order-event')).toHaveLength(7);
  });

  it('reads right to left in Arabic with names kept whole', async () => {
    await initTestI18n('ar');
    mocks.histories.set('101', history);
    await openAt('/erp/purchasing/101');

    const section = within(await screen.findByRole('region', { name: 'السجل' }, { timeout: 5000 }));
    const events = await section.findAllByTestId('purchase-order-event');
    expect(events[0].firstElementChild?.textContent).toBe('أُنشئ بواسطة \u2068Karim Aoun\u2069');
    expect(events[5].firstElementChild?.textContent).toBe('استُلم');
  });
});

describe('Editing the lines of a draft', () => {
  const canCreate = () =>
    createEffectiveAccess('erp', {
      permissions: ['erp:purchasing:view', 'erp:purchasing:create'],
    });

  afterEach(async () => {
    await initTestI18n('en');
  });

  it('replaces the lines of a draft, refusing to save a half filled line', async () => {
    mocks.effectiveAccess = canCreate();
    await openAt('/erp/purchasing/103');
    fireEvent.click(await screen.findByRole('button', { name: 'Edit lines' }, { timeout: 5000 }));

    const rows = screen.getAllByTestId('purchase-order-line-fields');
    expect(rows).toHaveLength(1);
    const [product] = within(rows[0]).getAllByRole('combobox');
    expect(product).toHaveValue('40');
    fireEvent.change(within(rows[0]).getByPlaceholderText('Qty'), { target: { value: '3' } });
    fireEvent.click(screen.getByRole('button', { name: '+ Add item' }));
    const added = screen.getAllByTestId('purchase-order-line-fields')[1];
    fireEvent.change(within(added).getByRole('combobox'), { target: { value: '41' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save lines' }));

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Not saved yet. Complete or remove the marked lines.'
    );
    expect(within(added).getByLabelText('Qty')).toHaveAccessibleDescription(
      'Enter a quantity above 0.'
    );
    expect(mocks.replaceItems).not.toHaveBeenCalled();

    fireEvent.change(within(added).getByPlaceholderText('Qty'), { target: { value: '1.5' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save lines' }));
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Not saved yet. The marked lines have no cost.'
    );
    expect(mocks.replaceItems).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole('button', { name: 'Use 0 for blank costs' }));
    fireEvent.click(screen.getByRole('button', { name: 'Save lines' }));

    await waitFor(() =>
      expect(mocks.replaceItems).toHaveBeenCalledWith({
        id: '103',
        body: {
          items: [
            { productId: '40', quantityOrdered: 3, unitCost: 5 },
            { productId: '41', quantityOrdered: 1.5, unitCost: 0 },
          ],
        },
      })
    );
    await waitFor(() =>
      expect(screen.queryByTestId('purchase-order-line-fields')).not.toBeInTheDocument()
    );
  });

  it('leaves out an added line nobody filled in, but not a saved line that was emptied', async () => {
    mocks.effectiveAccess = canCreate();
    await openAt('/erp/purchasing/103');
    fireEvent.click(await screen.findByRole('button', { name: 'Edit lines' }, { timeout: 5000 }));
    fireEvent.click(screen.getByRole('button', { name: '+ Add item' }));
    const saved = within(screen.getAllByTestId('purchase-order-line-fields')[0]);
    const before = ['Product', 'Qty', 'Cost'].map(
      (label) => saved.getByLabelText<HTMLInputElement>(label).value
    );
    const type = (values: string[]) =>
      ['Product', 'Qty', 'Cost'].forEach((label, index) =>
        fireEvent.change(saved.getByLabelText(label), { target: { value: values[index] } })
      );

    type(['', '', '']);
    fireEvent.click(screen.getByRole('button', { name: 'Save lines' }));
    await waitFor(() => expect(saved.getByLabelText('Product')).toHaveFocus());
    expect(saved.getByLabelText('Product')).toBeInvalid();
    expect(mocks.replaceItems).not.toHaveBeenCalled();

    type(before);
    fireEvent.click(screen.getByRole('button', { name: 'Save lines' }));
    await waitFor(() => expect(mocks.replaceItems).toHaveBeenCalledTimes(1));
    expect(mocks.replaceItems.mock.calls[0][0].body.items).toHaveLength(1);
  });

  it('refuses a quantity stored as zero, and names a total that is too large', async () => {
    mocks.effectiveAccess = canCreate();
    mocks.replaceItems.mockImplementation(async () => {
      const { ApiError } = await import('@voxire/voxie/erp/purchase_order/v1/client');
      throw new ApiError(
        400,
        JSON.stringify({ message: 'invalid purchase order: the order total is too large' })
      );
    });
    await openAt('/erp/purchasing/103');
    fireEvent.click(await screen.findByRole('button', { name: 'Edit lines' }, { timeout: 5000 }));
    const row = screen.getAllByTestId('purchase-order-line-fields')[0];
    fireEvent.change(within(row).getByPlaceholderText('Qty'), { target: { value: '0.0004' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save lines' }));
    expect(await screen.findByText('Enter a quantity of at least 0.001.')).toBeVisible();
    expect(mocks.replaceItems).not.toHaveBeenCalled();

    fireEvent.change(within(row).getByPlaceholderText('Qty'), { target: { value: '0.001' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save lines' }));
    await waitFor(() =>
      expect(screen.getByRole('alert')).toHaveTextContent(
        'A quantity, a cost or the order total is too large.'
      )
    );
  });

  it('says so when the order was sent before the lines were saved', async () => {
    mocks.effectiveAccess = canCreate();
    mocks.replaceItems.mockImplementation(async () => {
      const { ApiError } = await import('@voxire/voxie/erp/purchase_order/v1/client');
      throw new ApiError(
        409,
        JSON.stringify({ message: 'Only draft purchase orders can be edited' })
      );
    });
    await initTestI18n('ar');
    await openAt('/erp/purchasing/103');
    fireEvent.click(await screen.findByRole('button', { name: 'تعديل البنود' }, { timeout: 5000 }));
    fireEvent.click(screen.getByRole('button', { name: 'حفظ البنود' }));
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'لم يعد هذا الطلب مسودة، لذا لا يمكن تغيير بنوده. أعد تحميل الصفحة لرؤيته.'
    );
    expect(screen.getAllByTestId('purchase-order-line-fields')).toHaveLength(1);
  });

  it('offers editing only on drafts, to members who may change orders', async () => {
    await openAt('/erp/purchasing/103');
    await screen.findByRole('heading', { level: 2, name: 'PO-JR-1121-03' }, { timeout: 5000 });
    expect(screen.queryByRole('button', { name: 'Edit lines' })).not.toBeInTheDocument();

    cleanup();
    mocks.effectiveAccess = canCreate();
    await openAt('/erp/purchasing/102');
    await screen.findByRole('heading', { level: 2, name: 'PO-JR-1120-02' }, { timeout: 5000 });
    expect(screen.queryByRole('button', { name: 'Edit lines' })).not.toBeInTheDocument();
  });
});

describe('Receiving from the order page', () => {
  it('links an open order to Receiving, for members who may change orders', async () => {
    mocks.effectiveAccess = createEffectiveAccess('erp', {
      permissions: ['erp:purchasing:view', 'erp:purchasing:create'],
    });
    await openAt('/erp/purchasing/101');
    const link = await screen.findByRole('link', { name: 'Receive goods' }, { timeout: 5000 });
    expect(link.getAttribute('href')).toMatch(/^\/erp\/receiving\?order=/);
    expect(decodeURIComponent(link.getAttribute('href') ?? '')).toContain('101');
  });

  it('offers no receiving on drafts or to members who only read orders', async () => {
    await openAt('/erp/purchasing/101');
    await screen.findByRole('heading', { level: 2, name: 'PO-JR-1119-01' }, { timeout: 5000 });
    expect(screen.queryByRole('link', { name: 'Receive goods' })).not.toBeInTheDocument();

    cleanup();
    mocks.effectiveAccess = createEffectiveAccess('erp', {
      permissions: ['erp:purchasing:view', 'erp:purchasing:create'],
    });
    await openAt('/erp/purchasing/103');
    await screen.findByRole('heading', { level: 2, name: 'PO-JR-1121-03' }, { timeout: 5000 });
    expect(screen.queryByRole('link', { name: 'Receive goods' })).not.toBeInTheDocument();
  });
});
