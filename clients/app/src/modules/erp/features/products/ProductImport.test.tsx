import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { initTestI18n } from '../../shared/testing/i18n';
import ProductImport from './ProductImport';

const client = vi.hoisted(() => ({ listProducts: vi.fn(), createProduct: vi.fn() }));
const toast = vi.hoisted(() => ({ error: vi.fn(), success: vi.fn(), warning: vi.fn() }));

vi.mock('sonner', () => ({ toast }));
vi.mock('@voxire/api', async (importOriginal) => ({
  ...(await importOriginal<Record<string, unknown>>()),
  createOneKitClient: () => client,
}));

let catalog: Array<{ sku: string }>;
let leavePage: () => void;

function refusal(statusCode: number, message: string): Error {
  return Object.assign(new Error(`Request failed with status ${statusCode}`), {
    statusCode,
    body: JSON.stringify({ message }),
  });
}

async function choose(rows: string[]): Promise<void> {
  await userEvent.upload(
    screen.getByTestId('csv-file-input'),
    new File([['name,sku,category_id,supplier_id', ...rows].join('\n')], 'products.csv', {
      type: 'text/csv',
    })
  );
}

async function pressImport(count: number): Promise<void> {
  await userEvent.click(await screen.findByRole('button', { name: `Import ${count} rows` }));
}

const fileRows = (count: number): string[] =>
  Array.from({ length: count }, (_, i) => `Product ${i + 1},SKU-${i + 1},1,${i === 58 ? 99 : 2}`);

describe('product import dialog', () => {
  beforeAll(async () => {
    await initTestI18n('en');
  });

  beforeEach(() => {
    vi.clearAllMocks();
    catalog = [];
    client.listProducts.mockImplementation(async ({ search }: { search: string }) => ({
      products: catalog.filter(({ sku }) => sku.toLowerCase().startsWith(search.toLowerCase())),
      hasMore: false,
    }));
    client.createProduct.mockImplementation(
      async ({ sku, supplierId }: { sku: string; supplierId: string }) => {
        if (supplierId === '99') throw refusal(404, 'product reference not found in business');
        catalog.push({ sku });
      }
    );
    ({ unmount: leavePage } = render(
      <QueryClientProvider client={new QueryClient()}>
        <ProductImport />
      </QueryClientProvider>
    ));
  });

  it('names the failed row 60 and never saves the first rows twice', async () => {
    await choose(fileRows(100));
    await pressImport(100);

    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent('Rows saved this time: 58');
    expect(alert).toHaveTextContent(/Row .?60 \(SKU-59\).? was not saved/);
    expect(alert).toHaveTextContent('product reference not found in business');

    await pressImport(42);
    await screen.findByRole('button', { name: 'Import 1 rows' });
    expect(catalog).toHaveLength(99);
    expect(new Set(catalog.map(({ sku }) => sku)).size).toBe(99);
    expect(toast.success).not.toHaveBeenCalled();
  });

  it('refuses the same file the second time', async () => {
    const rows = fileRows(3);
    await choose(rows);
    await pressImport(3);
    await waitFor(() => expect(toast.success).toHaveBeenCalledWith('Imported 3 rows'));

    await choose(rows);
    await pressImport(3);
    expect(await screen.findByRole('alert')).toHaveTextContent(
      /already used by one of your products, rows: .?2 \(SKU-1\).?, .?3 \(SKU-2\).?, .?4 \(SKU-3\)/
    );
    expect(catalog).toHaveLength(3);
  });

  it('finds an existing SKU that is not on the first page of matches', async () => {
    client.listProducts
      .mockResolvedValueOnce({ products: [{ sku: 'SKU-10' }], hasMore: true })
      .mockResolvedValueOnce({ products: [{ sku: 'sku-1' }], hasMore: false });

    await choose(fileRows(1));
    await pressImport(1);
    expect(await screen.findByRole('alert')).toHaveTextContent('already used');
    expect(client.listProducts).toHaveBeenLastCalledWith(
      expect.objectContaining({ search: 'SKU-1', offset: 500 })
    );
    expect(client.createProduct).not.toHaveBeenCalled();
  });

  it('does not import, and says why, when the matches cannot all be read', async () => {
    client.listProducts.mockResolvedValue({ products: [{ sku: 'SKU-10' }], hasMore: true });

    await choose(fileRows(1));
    await pressImport(1);
    expect(await screen.findByRole('alert')).toHaveTextContent('Too many products match SKU SKU-1');
    expect(client.createProduct).not.toHaveBeenCalled();
  });

  it('does not import, and says why, when the check for existing SKUs fails', async () => {
    client.listProducts.mockRejectedValue(refusal(403, 'You cannot view products'));

    await choose(fileRows(2));
    await pressImport(2);
    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent('No row was sent');
    expect(alert).toHaveTextContent('You cannot view products');
    expect(client.createProduct).not.toHaveBeenCalled();
    expect(screen.getByRole('button', { name: 'Import 2 rows' })).toBeEnabled();
  });

  it('stops when the person leaves the page, and says how many rows were saved', async () => {
    let answer = (): void => undefined;
    client.createProduct.mockImplementationOnce(async ({ sku }: { sku: string }) => {
      await new Promise<void>((resolve) => {
        answer = resolve;
      });
      catalog.push({ sku });
    });

    await choose(fileRows(3));
    await pressImport(3);
    await waitFor(() => expect(client.createProduct).toHaveBeenCalledTimes(1));
    leavePage();
    answer();

    await waitFor(() =>
      expect(toast.warning).toHaveBeenCalledWith(
        expect.stringContaining('Rows saved this time: 1'),
        expect.anything()
      )
    );
    expect(catalog).toEqual([{ sku: 'SKU-1' }]);
    expect(client.createProduct).toHaveBeenCalledTimes(1);
  });

  it('asks the person to check a row that got no answer, and does not send it again', async () => {
    client.createProduct.mockRejectedValueOnce(new TypeError('Failed to fetch'));

    await choose(fileRows(2));
    await pressImport(2);
    expect(await screen.findByRole('alert')).toHaveTextContent(/Check row .?2 \(SKU-1\)/);

    await pressImport(1);
    await waitFor(() => expect(toast.success).toHaveBeenCalledWith('Imported 1 rows'));
    expect(catalog).toEqual([{ sku: 'SKU-2' }]);
    expect(screen.getByRole('alert')).toHaveTextContent(/Check row .?2 \(SKU-1\)/);
  });
});
