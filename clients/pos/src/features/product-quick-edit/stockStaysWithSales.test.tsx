/**
 * The stock shown here is a copy that sales outdate. Saving another field must
 * not send that copy, or the server sets the count back over the sale.
 */
import React from 'react';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { UpdateMenuItemRequest } from '@voxire/voxie/pos/menu_item/v1/types';
import { switchLanguage } from '../../test/i18n';
import ProductQuickEditScreen from './index';

const updateMenuItem = vi.hoisted(() =>
  vi.fn(async (_request: UpdateMenuItemRequest) => ({ message: '' }))
);
const toastMock = vi.hoisted(() => ({ success: vi.fn(), error: vi.fn() }));
const menu = vi.hoisted(() => ({
  items: [] as { id: string; name: string; salePrice: number; stock?: number }[],
}));

vi.mock('@voxire/api', () => ({
  createOneKitClient: () => ({ updateMenuItem }),
}));

vi.mock('sonner', () => ({ toast: toastMock }));

vi.mock('../menu-items/useMenuItems', () => ({
  useMenuItems: () => ({
    items: menu.items,
    categories: [],
    loading: false,
    error: null,
    reload: vi.fn(),
  }),
}));

vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));

const priceInput = () => screen.getAllByRole('spinbutton')[0]!;
const stockInput = () => screen.getAllByRole('spinbutton')[1]!;

async function save(times: number) {
  fireEvent.click(screen.getByRole('button', { name: 'Save' }));
  await waitFor(() => expect(toastMock.success).toHaveBeenCalledTimes(times));
  return updateMenuItem.mock.calls[times - 1]![0].body;
}

describe('stock in the product quick edit', () => {
  beforeEach(async () => {
    vi.clearAllMocks();
    menu.items = [{ id: '5', name: 'Latte', salePrice: 4, stock: 10 }];
    await switchLanguage('en');
  });
  afterEach(() => cleanup());

  it('leaves the stock out when a sale moved it and only the price changed', async () => {
    const { rerender } = render(<ProductQuickEditScreen />);
    menu.items = [{ id: '5', name: 'Latte', salePrice: 4, stock: 7 }];
    rerender(<ProductQuickEditScreen />);

    fireEvent.change(priceInput(), { target: { value: '5' } });
    const body = await save(1);

    expect(body).toEqual({ name: 'Latte', salePrice: 5, isActive: true });
    expect(body).not.toHaveProperty('stock');
  });

  it('sends the stock the cashier typed, zero included', async () => {
    render(<ProductQuickEditScreen />);
    fireEvent.change(stockInput(), { target: { value: '0' } });

    expect(await save(1)).toEqual({ name: 'Latte', salePrice: 4, stock: 0, isActive: true });
  });

  it('sends a typed stock once, not again with the next price', async () => {
    render(<ProductQuickEditScreen />);
    fireEvent.change(stockInput(), { target: { value: '12' } });
    expect(await save(1)).toHaveProperty('stock', 12);

    fireEvent.change(priceInput(), { target: { value: '5' } });
    expect(await save(2)).not.toHaveProperty('stock');
  });

  it('refuses a stock the cashier emptied', async () => {
    render(<ProductQuickEditScreen />);
    fireEvent.change(stockInput(), { target: { value: '' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    await waitFor(() =>
      expect(toastMock.error).toHaveBeenCalledWith('Enter a valid stock count before saving.')
    );
    expect(updateMenuItem).not.toHaveBeenCalled();
  });
});
