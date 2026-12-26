import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import ImportCSV, { type ImportOutcome } from './ImportCSV';

const toast = vi.hoisted(() => ({
  error: vi.fn(),
  success: vi.fn(),
}));

vi.mock('sonner', () => ({ toast }));

describe('ImportCSV', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('waits for the import mutation before showing success', async () => {
    const user = userEvent.setup();
    let resolveImport: (() => void) | undefined;
    const onImport = vi.fn(
      () =>
        new Promise<ImportOutcome>((resolve) => {
          resolveImport = () => resolve({ saved: 1, remaining: [] });
        })
    );

    render(<ImportCSV onImport={onImport} />);
    const input = screen.getByTestId('csv-file-input');
    await user.upload(
      input,
      new File(['name,sku\nCoffee,COF-1'], 'products.csv', { type: 'text/csv' })
    );
    await screen.findByText('Preview (1 rows)');

    fireEvent.click(screen.getByRole('button', { name: 'Import 1 rows' }));
    expect(onImport).toHaveBeenCalledWith([
      { number: 2, values: { name: 'Coffee', sku: 'COF-1' } },
    ]);
    expect(toast.success).not.toHaveBeenCalled();

    resolveImport?.();
    await waitFor(() => expect(toast.success).toHaveBeenCalledWith('Imported 1 rows'));
  });

  it('keeps quoted commas, escaped quotes and embedded newlines in one field', async () => {
    const user = userEvent.setup();
    const onImport = vi.fn().mockResolvedValue({ saved: 1, remaining: [] });

    render(<ImportCSV onImport={onImport} />);
    const input = screen.getByTestId('csv-file-input');
    await user.upload(
      input,
      new File(
        ['name,description,sku\n"Widget, Large","Say ""hi""\nsecond line",COF-1'],
        'products.csv',
        { type: 'text/csv' }
      )
    );
    await screen.findByText('Preview (1 rows)');

    await user.click(screen.getByRole('button', { name: 'Import 1 rows' }));
    await waitFor(() =>
      expect(onImport).toHaveBeenCalledWith([
        {
          number: 2,
          values: { name: 'Widget, Large', description: 'Say "hi"\nsecond line', sku: 'COF-1' },
        },
      ])
    );
  });

  it('numbers rows as they are in the file when it has empty lines', async () => {
    const user = userEvent.setup();
    const onImport = vi.fn().mockResolvedValue({ saved: 2, remaining: [] });

    render(<ImportCSV onImport={onImport} />);
    await user.upload(
      screen.getByTestId('csv-file-input'),
      new File(['name,sku\nCoffee,COF-1\n\n,\nTea,TEA-1'], 'products.csv', { type: 'text/csv' })
    );
    await user.click(await screen.findByRole('button', { name: 'Import 2 rows' }));
    expect(onImport).toHaveBeenCalledWith([
      expect.objectContaining({ number: 2 }),
      expect.objectContaining({ number: 5 }),
    ]);
  });

  it('keeps the preview and reports a failed mutation', async () => {
    const user = userEvent.setup();
    const onImport = vi.fn().mockRejectedValue(new Error('Row 2: supplier_id is required'));

    render(<ImportCSV onImport={onImport} />);
    const input = screen.getByTestId('csv-file-input');
    await user.upload(
      input,
      new File(['name,sku\nCoffee,COF-1'], 'products.csv', { type: 'text/csv' })
    );
    await screen.findByText('Preview (1 rows)');

    await user.click(screen.getByRole('button', { name: 'Import 1 rows' }));
    await waitFor(() => expect(toast.error).toHaveBeenCalledWith('Row 2: supplier_id is required'));
    expect(screen.getByText('Preview (1 rows)')).toBeInTheDocument();
    expect(toast.success).not.toHaveBeenCalled();
  });
  it('keeps only the rows that are left, and a row to check stays on screen', async () => {
    const user = userEvent.setup();
    const onImport = vi
      .fn()
      .mockImplementationOnce(async (rows) => ({
        saved: 0,
        remaining: rows.slice(1),
        notices: ['Rows saved: 0'],
        check: 'Check row 2',
      }))
      .mockResolvedValueOnce({ saved: 1, remaining: [] });

    render(<ImportCSV onImport={onImport} />);
    await user.upload(
      screen.getByTestId('csv-file-input'),
      new File(['name,sku\nCoffee,COF-1\nTea,TEA-1'], 'products.csv', { type: 'text/csv' })
    );
    await user.click(await screen.findByRole('button', { name: 'Import 2 rows' }));

    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent('Check row 2');
    expect(alert).toHaveTextContent('Rows saved: 0');
    expect(screen.queryByText('COF-1')).not.toBeInTheDocument();
    expect(toast.success).not.toHaveBeenCalled();

    await user.click(screen.getByRole('button', { name: 'Import 1 rows' }));
    await waitFor(() => expect(toast.success).toHaveBeenCalledWith('Imported 1 rows'));
    expect(onImport).toHaveBeenLastCalledWith([
      { number: 3, values: { name: 'Tea', sku: 'TEA-1' } },
    ]);
    expect(screen.getByRole('alert')).toHaveTextContent('Check row 2');
    expect(screen.queryByRole('button', { name: /^Import \d/ })).not.toBeInTheDocument();
  });
});
