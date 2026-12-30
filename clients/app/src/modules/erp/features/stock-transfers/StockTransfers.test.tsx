import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi, beforeAll } from 'vitest';
import StockTransfers from './StockTransfers';
import { initTestI18n } from '../../shared/testing/i18n';
import { createEffectiveAccess } from '../../../../../test/effectiveAccess';

const mocks = vi.hoisted(() => ({
  createTransfer: vi.fn(),
  updateTransferStatus: vi.fn(),
  useStockTransfers: vi.fn(),
  effectiveAccess: undefined as unknown,
  refetch: vi.fn(),
}));

// i18next is deliberately not mocked. An identity `t` makes an assertion and
// the component agree on a key, so neither notices the key never resolves
// (rtylr#1269). The real locale files mean the copy below also proves the lookup.

vi.mock('@voxire/components', () => ({
  HelmetContainer: () => null,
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

vi.mock('./useStockTransfers', () => ({
  useStockTransfers: mocks.useStockTransfers,
  useCreateStockTransfer: () => ({
    mutateAsync: mocks.createTransfer,
    isPending: false,
  }),
  useUpdateStockTransferStatus: () => ({
    mutate: mocks.updateTransferStatus,
    isPending: false,
  }),
}));

vi.mock('../warehouses/useWarehouses', () => ({
  useWarehouses: () => ({
    data: [
      { id: '1', name: 'Main warehouse' },
      { id: '2', name: 'Overflow warehouse' },
    ],
  }),
}));

// Two pages of one product each, filtered by the search as the server does it.
vi.mock('../products/useProducts', () => ({
  useProducts: ({ page, search }: { page: number; search: string }) => {
    const matches = [
      { id: '11', name: 'Widget', sku: 'W-11' },
      { id: '12', name: 'Gadget', sku: 'G-12' },
    ].filter((product) => product.name.toLowerCase().includes(search.toLowerCase()));
    return {
      data: {
        products: matches.slice(page - 1, page),
        hasMore: matches.length > page,
        total: matches.length,
      },
      isLoading: false,
    };
  },
}));

beforeAll(async () => {
  await initTestI18n('en');
});

describe('StockTransfers', () => {
  beforeEach(() => {
    mocks.createTransfer.mockReset();
    mocks.createTransfer.mockResolvedValue({ transferId: '1' });
    mocks.updateTransferStatus.mockReset();
    mocks.updateTransferStatus.mockImplementation((_request, callbacks) =>
      callbacks?.onSuccess?.()
    );
    mocks.useStockTransfers.mockReset();
    mocks.useStockTransfers.mockReturnValue({
      data: { stockTransfers: [], hasMore: false },
      isLoading: false,
      isError: false,
      refetch: mocks.refetch,
    });
    mocks.refetch.mockReset();
    mocks.effectiveAccess = createEffectiveAccess('erp', { isOwner: true });
  });

  it('hides the New Transfer action for an operator, who lacks erp:inventory:transfer', () => {
    mocks.effectiveAccess = createEffectiveAccess('erp', { permissions: ['erp:inventory:view'] });
    render(<StockTransfers />);

    expect(screen.queryByRole('button', { name: 'New Transfer' })).not.toBeInTheDocument();
  });

  it('names the warehouses for someone who only sees stock, and offers nothing to change', () => {
    mocks.effectiveAccess = createEffectiveAccess('erp', { permissions: ['erp:inventory:view'] });
    mocks.useStockTransfers.mockReturnValue({
      data: {
        stockTransfers: [
          { id: '9', fromWarehouseId: '1', toWarehouseId: '2', status: 'in_transit', items: [] },
        ],
        hasMore: false,
      },
      isLoading: false,
      isError: false,
      refetch: mocks.refetch,
    });
    render(<StockTransfers />);

    expect(screen.getByText('Main warehouse')).toBeInTheDocument();
    expect(screen.getByText('Overflow warehouse')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'New Transfer' })).not.toBeInTheDocument();
    expect(
      screen.queryByRole('button', { name: 'Receive stock transfer #9' })
    ).not.toBeInTheDocument();
  });

  it('lets someone who moves stock but does not manage warehouses fill in the form', () => {
    mocks.effectiveAccess = createEffectiveAccess('erp', {
      permissions: ['erp:inventory:view', 'erp:inventory:transfer'],
    });
    render(<StockTransfers />);

    fireEvent.click(screen.getAllByRole('button', { name: 'New Transfer' })[0]);
    expect(screen.getAllByRole('option', { name: 'Main warehouse' })).toHaveLength(2);
  });

  it('offers a receive action for a transfer and sends the received status', async () => {
    mocks.useStockTransfers.mockReturnValue({
      data: {
        stockTransfers: [
          {
            id: '9',
            fromWarehouseId: '1',
            toWarehouseId: '2',
            status: 'in_transit',
            items: [{ productId: '11', quantity: 2 }],
          },
        ],
        hasMore: false,
      },
      isLoading: false,
      isError: false,
      refetch: mocks.refetch,
    });
    render(<StockTransfers />);

    fireEvent.click(screen.getByRole('button', { name: 'Receive stock transfer #9' }));

    await waitFor(() =>
      expect(mocks.updateTransferStatus).toHaveBeenCalledWith(
        { id: '9', body: { status: 'received' } },
        expect.objectContaining({ onSuccess: expect.any(Function), onError: expect.any(Function) })
      )
    );
  });

  it('submits the selected product and positive quantity instead of an empty draft', async () => {
    render(<StockTransfers />);

    const [headerAction] = screen.getAllByRole('button', { name: 'New Transfer' });
    fireEvent.click(headerAction);
    const selects = screen.getAllByRole('combobox');
    fireEvent.change(selects[0], { target: { value: '1' } });
    fireEvent.change(selects[1], { target: { value: '2' } });
    fireEvent.change(selects[2], { target: { value: '11' } });
    fireEvent.change(screen.getByRole('textbox', { name: 'Quantity for transfer item 1' }), {
      target: { value: '3' },
    });
    fireEvent.click(screen.getByRole('button', { name: 'Create Draft' }));

    await waitFor(() =>
      expect(mocks.createTransfer).toHaveBeenCalledWith({
        fromWarehouseId: '1',
        toWarehouseId: '2',
        notes: '',
        items: [{ productId: '11', quantity: 3 }],
      })
    );
  });

  describe('a half filled line', () => {
    const product = (number: number) =>
      screen.getByRole('combobox', { name: `Product for transfer item ${number}` });
    const quantity = (number: number) =>
      screen.getByRole('textbox', { name: `Quantity for transfer item ${number}` });
    const submit = () => fireEvent.click(screen.getByRole('button', { name: 'Create Draft' }));

    beforeEach(() => {
      render(<StockTransfers />);
      fireEvent.click(screen.getAllByRole('button', { name: 'New Transfer' })[0]);
      const [from, to] = screen.getAllByRole('combobox');
      fireEvent.change(from, { target: { value: '1' } });
      fireEvent.change(to, { target: { value: '2' } });
      fireEvent.click(screen.getByRole('button', { name: '+ Add item' }));
      fireEvent.change(product(1), { target: { value: '11' } });
      fireEvent.change(quantity(1), { target: { value: '3' } });
    });

    it('stops a transfer when it has no product', async () => {
      fireEvent.change(quantity(2), { target: { value: '5' } });
      submit();

      await waitFor(() => expect(product(2)).toHaveFocus());
      expect(mocks.createTransfer).not.toHaveBeenCalled();
      expect(product(2)).toHaveAccessibleDescription('Choose a product.');
      expect(product(1)).not.toBeInvalid();
      expect(screen.getByRole('alert')).toHaveTextContent('Not saved yet.');
    });

    it('stops a transfer when it has no quantity', async () => {
      fireEvent.change(product(2), { target: { value: '11' } });
      submit();

      await waitFor(() => expect(quantity(2)).toHaveFocus());
      expect(mocks.createTransfer).not.toHaveBeenCalled();
      expect(quantity(2)).toHaveAccessibleDescription('Enter a quantity above 0.');
    });

    it('sends focus to the search when it found no product to choose', async () => {
      fireEvent.change(product(2), { target: { value: '11' } });
      fireEvent.change(product(1), { target: { value: '' } });
      const search = screen.getByRole('textbox', { name: 'Search products' });
      fireEvent.change(search, { target: { value: 'nothing like it' } });
      expect(product(1)).toBeDisabled();
      submit();

      await waitFor(() => expect(search).toHaveFocus());
      expect(mocks.createTransfer).not.toHaveBeenCalled();
      expect(product(1)).toHaveAccessibleDescription('Choose a product.');
    });

    it('says what is missing when it is the only line', async () => {
      fireEvent.change(quantity(1), { target: { value: '' } });
      submit();

      await waitFor(() => expect(quantity(1)).toHaveFocus());
      expect(mocks.createTransfer).not.toHaveBeenCalled();
    });

    it('is left out when nobody used it', async () => {
      submit();

      await waitFor(() => expect(mocks.createTransfer).toHaveBeenCalledTimes(1));
      expect(mocks.createTransfer.mock.calls[0][0].items).toEqual([
        { productId: '11', quantity: 3 },
      ]);
    });
  });

  describe('a product chosen before the list changed', () => {
    const line = (number: number): HTMLSelectElement =>
      screen.getByRole('combobox', { name: `Product for transfer item ${number}` });
    const shown = (number: number): string | undefined =>
      line(number).selectedOptions[0]?.textContent?.trim();
    const search = (value: string): void => {
      fireEvent.change(screen.getByRole('textbox', { name: 'Search products' }), {
        target: { value },
      });
    };
    const openWithWidget = (): void => {
      render(<StockTransfers />);
      fireEvent.click(screen.getAllByRole('button', { name: 'New Transfer' })[0]);
      const [from, to] = screen.getAllByRole('combobox');
      fireEvent.change(from, { target: { value: '1' } });
      fireEvent.change(to, { target: { value: '2' } });
      fireEvent.change(line(1), { target: { value: '11' } });
      fireEvent.click(screen.getByRole('button', { name: '+ Add item' }));
    };

    it.each([
      ['searching', () => search('gadget')],
      ['paging', () => fireEvent.click(screen.getByRole('button', { name: /next/i }))],
    ])('stays shown in its own line after %s, and is what is sent', async (_how, change) => {
      openWithWidget();
      change();

      expect(shown(1)).toBe('Widget (W-11)');
      expect(within(line(2)).queryByRole('option', { name: 'Widget (W-11)' })).toBeNull();

      fireEvent.change(line(2), { target: { value: '12' } });
      const [first, second] = screen.getAllByRole('textbox', {
        name: /^Quantity for transfer item/,
      });
      fireEvent.change(first, { target: { value: '3' } });
      fireEvent.change(second, { target: { value: '4' } });
      search('');
      expect([shown(1), shown(2)]).toEqual(['Widget (W-11)', 'Gadget (G-12)']);
      fireEvent.click(screen.getByRole('button', { name: 'Create Draft' }));

      await waitFor(() => expect(mocks.createTransfer).toHaveBeenCalledTimes(1));
      expect(mocks.createTransfer).toHaveBeenCalledWith({
        fromWarehouseId: '1',
        toWarehouseId: '2',
        notes: '',
        items: [
          { productId: '11', quantity: 3 },
          { productId: '12', quantity: 4 },
        ],
      });
    });

    it('stays shown when nothing matches, and can still be cleared', () => {
      openWithWidget();
      search('nothing like it');

      expect(shown(1)).toBe('Widget (W-11)');
      expect(line(1)).toBeEnabled();
      expect(line(2)).toBeDisabled();
      fireEvent.change(line(1), { target: { value: '' } });
      expect(line(1)).toHaveValue('');
    });

    it('moves up with its line when the line above is removed', () => {
      openWithWidget();
      search('gadget');
      fireEvent.change(line(2), { target: { value: '12' } });
      search('widget');
      fireEvent.click(screen.getByRole('button', { name: 'Remove transfer item 1' }));

      expect(shown(1)).toBe('Gadget (G-12)');
    });
  });
});

describe('StockTransfers empty state', () => {
  beforeEach(() => {
    mocks.refetch.mockReset();
    mocks.useStockTransfers.mockReset();
    mocks.useStockTransfers.mockReturnValue({
      data: { stockTransfers: [], hasMore: false },
      isLoading: false,
      isError: false,
      refetch: mocks.refetch,
    });
    mocks.effectiveAccess = createEffectiveAccess('erp', { isOwner: true });
  });

  it('shows the create action and opens the create form with inventory transfer permission', () => {
    mocks.effectiveAccess = createEffectiveAccess('erp', {
      permissions: ['erp:inventory:transfer'],
    });
    render(<StockTransfers />);

    const title = screen.getByText('No transfers');
    expect(title).toBeInTheDocument();
    expect(screen.getByText('Create your first stock transfer')).toBeInTheDocument();

    const emptyState = title.parentElement as HTMLElement;
    fireEvent.click(within(emptyState).getByRole('button', { name: 'New Transfer' }));

    expect(screen.getByText('New Stock Transfer')).toBeInTheDocument();
    expect(mocks.refetch).not.toHaveBeenCalled();
  });

  it('falls back to Refresh without inventory transfer permission', () => {
    mocks.effectiveAccess = createEffectiveAccess('erp', { permissions: ['erp:inventory:view'] });
    render(<StockTransfers />);

    const title = screen.getByText('No transfers');
    const emptyState = title.parentElement as HTMLElement;

    expect(screen.queryByText('Create your first stock transfer')).not.toBeInTheDocument();
    expect(
      within(emptyState).queryByRole('button', { name: 'New Transfer' })
    ).not.toBeInTheDocument();

    fireEvent.click(within(emptyState).getByRole('button', { name: 'Refresh' }));

    expect(mocks.refetch).toHaveBeenCalledTimes(1);
    expect(screen.queryByText('New Stock Transfer')).not.toBeInTheDocument();
  });
});
