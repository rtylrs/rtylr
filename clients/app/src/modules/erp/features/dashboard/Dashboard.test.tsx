import React from 'react';
import fs from 'node:fs';
import path from 'node:path';
import i18next from 'i18next';
import { fireEvent, render, screen } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import Dashboard from './Dashboard';
import { initTestI18n } from '../../shared/testing/i18n';

const dashboardState = vi.hoisted(() => ({ error: false, refetch: vi.fn() }));

// i18next is deliberately not mocked. An identity `t` makes an assertion and
// the component agree on a key, so neither notices the key never resolves
// (rtylr#1269). The real locale files mean the copy below also proves the lookup.

vi.mock('@tanstack/react-router', () => ({
  Link: ({
    children,
    to,
    className,
    style,
    ...props
  }: React.PropsWithChildren<{
    to: string;
    className?: string;
    style?: React.CSSProperties;
  }>) => (
    <a href={to} className={className} style={style} {...props}>
      {children}
    </a>
  ),
}));

vi.mock('../inventory/useInventory', () => ({
  useLowStock: () => ({
    data: [
      {
        productName: 'Espresso Beans',
        sku: 'ESP-01',
        stockQuantity: 4,
        lowStockThreshold: 8,
        unit: 'kg',
      },
    ],
    isLoading: false,
  }),
}));

vi.mock('../../shared/hooks/queries/useDashboardStats', () => ({
  useDashboardStats: () => ({
    data: dashboardState.error
      ? undefined
      : {
          totalProducts: 234,
          lowStockCount: 1,
          pendingOrders: 1,
          totalSuppliers: 1,
          inventoryValue: 245561.2,
          lowStockItems: [
            {
              productId: 1,
              name: 'Espresso Beans',
              sku: 'ESP-01',
              stock: 4,
              minStock: 8,
              unit: 'kg',
              warehouseName: '',
            },
          ],
          recentOrders: [
            {
              id: 17,
              poNumber: 'PO-17',
              status: 'Pending Approval',
              supplier: 'North Roast',
              total: 120,
              date: '2026-06-05',
            },
          ],
          topCategories: [],
        },
    isError: dashboardState.error,
    isLoading: false,
    refetch: dashboardState.refetch,
  }),
}));

vi.mock('../purchasing/usePurchaseOrders', () => ({
  usePurchaseOrders: () => ({
    data: {
      orders: [
        {
          id: 17,
          status: 'Pending Approval',
          supplier: 'North Roast',
          total: '$120.00',
          date: '2026-06-05',
        },
      ],
    },
    isLoading: false,
  }),
}));

vi.mock('../products/useProducts', () => ({
  useProducts: () => ({
    data: {
      products: [{ id: 1, name: 'Espresso Beans', salePrice: 25, stock: 12 }],
    },
    isLoading: false,
  }),
  useCreateProduct: () => ({
    isPending: false,
    mutate: vi.fn(),
  }),
  useUpdateProduct: () => ({
    isPending: false,
    mutate: vi.fn(),
  }),
  useProductAttributes: () => ({
    data: undefined,
    isLoading: false,
  }),
  useProductFull: () => ({
    data: undefined,
    isLoading: false,
  }),
}));

vi.mock('../suppliers/useSuppliers', () => ({
  useSuppliers: () => ({
    data: { suppliers: [{ id: 1, name: 'North Roast' }] },
    isLoading: false,
  }),
}));

vi.mock('../categories/useCategories', () => ({
  useCategories: () => ({
    data: [],
    isLoading: false,
  }),
}));

vi.mock('../brands/useBrands', () => ({
  useBrands: () => ({
    data: [],
    isLoading: false,
  }),
}));

vi.mock('../../shared/hooks/useActivity', () => ({
  useActivity: () => ({
    data: [
      {
        id: 'a1',
        entityType: 'product',
        action: 'updated',
        description: '',
        createdAt: new Date().toISOString(),
      },
    ],
  }),
}));

function renderDashboard() {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });

  return render(
    <QueryClientProvider client={queryClient}>
      <Dashboard />
    </QueryClientProvider>
  );
}

beforeAll(async () => {
  await initTestI18n('en');
});

describe('Dashboard layout', () => {
  beforeEach(() => {
    dashboardState.error = false;
    dashboardState.refetch.mockClear();
  });

  it('uses the full content width on large screens', () => {
    const { container } = renderDashboard();

    expect(screen.getByRole('heading', { name: 'Inventory Overview' })).toBeInTheDocument();
    expect(screen.getByText('234')).toBeInTheDocument();
    expect(container.firstElementChild).toHaveClass('w-full');
    expect(container.firstElementChild).toHaveClass('min-w-0');
  });

  it('shows the inventory value from the server and says it matches Valuation', () => {
    renderDashboard();

    expect(screen.getByText('$245,561.20')).toBeInTheDocument();
    expect(screen.getByText('Stock on hand at purchase cost, as in Valuation')).toBeInTheDocument();
  });

  it('describes a Recent Activity row that has no stored description', () => {
    renderDashboard();

    expect(screen.getByText('Product updated')).toBeInTheDocument();
  });

  it('counts the low stock badge through the locale', () => {
    renderDashboard();

    expect(screen.getByText('1 item')).toBeInTheDocument();
  });

  it('shows an error state instead of fabricated dashboard values', () => {
    dashboardState.error = true;

    renderDashboard();

    expect(screen.getByRole('alert')).toHaveTextContent('Something went wrong. Please try again.');
    expect(screen.queryByText('234')).not.toBeInTheDocument();
    expect(screen.queryByText('$300.00')).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'Refresh' }));
    expect(dashboardState.refetch).toHaveBeenCalled();
  });
});

describe('Low Stock badge count in each language', () => {
  const read = (lang: string) =>
    JSON.parse(fs.readFileSync(path.resolve(__dirname, `../../locales/${lang}/erp.json`), 'utf8'));
  const count = async (lang: string, n: number) => {
    const i18n = i18next.createInstance();
    await i18n.init({ lng: lang, resources: { [lang]: { translation: read(lang) } } });
    return i18n.t('dashboard.lowStockCount', { count: n });
  };

  it.each(['en', 'ar', 'fr'])('has a %s key for every plural form the language uses', (lang) => {
    const keys = Object.keys(read(lang).dashboard);
    for (const form of new Intl.PluralRules(lang).resolvedOptions().pluralCategories) {
      expect(keys).toContain(`lowStockCount_${form}`);
    }
  });

  it.each([
    ['en', 18, '18 items'],
    ['ar', 3, '3 أصناف'],
    ['ar', 18, '18 صنفًا'],
    ['ar', 100, '100 صنف'],
    ['fr', 18, '18 articles'],
  ])('reads %s %i as "%s"', async (lang, n, text) => {
    expect(await count(lang, n)).toBe(text);
  });
});
