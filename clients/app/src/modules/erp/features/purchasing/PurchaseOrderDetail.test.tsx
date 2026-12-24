import React from 'react';
import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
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
  getPurchaseOrder: vi.fn(),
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
  ]);
  mocks.getPurchaseOrder.mockClear();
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
