import React from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { validateAdjustInventoryRequest } from '@voxire/voxie/erp/inventory/v1/types';
import QuickStockAdjust from './QuickStockAdjust';
import { initTestI18n } from '../testing/i18n';

const mocks = vi.hoisted(() => ({
  adjust: vi.fn(),
  warehouses: [] as { id: string; name: string }[],
}));

vi.mock('../../features/inventory/useInventory', () => ({
  useAdjustInventory: () => ({ mutate: mocks.adjust, isPending: false }),
}));

vi.mock('../../features/warehouses/useWarehouses', () => ({
  useWarehouses: () => ({ data: mocks.warehouses }),
}));

vi.mock('sonner', () => ({ toast: { success: vi.fn(), error: vi.fn() } }));

beforeAll(async () => {
  await initTestI18n('en');
});

describe('QuickStockAdjust', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.warehouses = [{ id: '4', name: 'Hamra Cafe' }];
  });

  it('lowers stock as an adjustment the contract accepts', async () => {
    const user = userEvent.setup();
    render(<QuickStockAdjust productId="42" currentStock={4} />);

    await user.click(screen.getByRole('button', { name: 'Decrease stock' }));

    const [request] = mocks.adjust.mock.calls[0];
    expect(validateAdjustInventoryRequest(request)).toEqual([]);
    expect(request).toEqual({
      productId: '42',
      change: -1,
      type: 'adjustment',
      notes: 'Quick stock adjustment',
    });
    expect(screen.getByText('3')).toBeInTheDocument();
  });

  it('lets the server pick the only warehouse on an increase', async () => {
    const user = userEvent.setup();
    render(<QuickStockAdjust productId="42" currentStock={4} />);

    expect(screen.queryByRole('combobox')).not.toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Increase stock' }));

    const [request] = mocks.adjust.mock.calls[0];
    expect(validateAdjustInventoryRequest(request)).toEqual([]);
    expect(request).toEqual({
      productId: '42',
      change: 1,
      type: 'adjustment',
      notes: 'Quick stock adjustment',
    });
  });

  it('requires a warehouse when the business has several', async () => {
    mocks.warehouses = [
      { id: '4', name: 'Hamra Cafe' },
      { id: '5', name: 'Mar Mikhael Cafe' },
    ];
    const user = userEvent.setup();
    render(<QuickStockAdjust productId="42" currentStock={4} />);

    expect(screen.getByRole('button', { name: 'Increase stock' })).toBeDisabled();
    fireEvent.change(screen.getByRole('combobox', { name: 'Warehouse for this change' }), {
      target: { value: '5' },
    });
    await user.click(screen.getByRole('button', { name: 'Increase stock' }));

    expect(mocks.adjust).toHaveBeenCalledWith(
      expect.objectContaining({ productId: '42', change: 1, warehouseId: '5' }),
      expect.anything()
    );
  });

  it('does not lower stock below zero', () => {
    render(<QuickStockAdjust productId="42" currentStock={0} />);

    expect(screen.getByRole('button', { name: 'Decrease stock' })).toBeDisabled();
  });
});
