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
  items: [] as {
    id: string;
    name: string;
    salePrice: number;
    stock?: number;
    trackInventory?: boolean;
    isActive?: boolean;
  }[],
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

    expect(body).toEqual({ salePrice: 5 });
    expect(Object.keys(body ?? {})).toEqual(['salePrice']);
  });

  it('sends the stock the cashier typed, zero included', async () => {
    render(<ProductQuickEditScreen />);
    fireEvent.change(stockInput(), { target: { value: '0' } });

    expect(await save(1)).toEqual({ stock: 0 });
  });

  it('sends a typed stock once, not again with the next price', async () => {
    render(<ProductQuickEditScreen />);
    fireEvent.change(stockInput(), { target: { value: '12' } });
    expect(await save(1)).toHaveProperty('stock', 12);

    fireEvent.change(priceInput(), { target: { value: '5' } });
    expect(await save(2)).not.toHaveProperty('stock');
  });

  it('shows the stock a sale left and keeps what the cashier typed', async () => {
    const { rerender } = render(<ProductQuickEditScreen />);
    fireEvent.change(priceInput(), { target: { value: '5' } });
    expect(stockInput()).toHaveProperty('value', '10');

    menu.items = [{ id: '5', name: 'Latte', salePrice: 4.5, stock: 7 }];
    rerender(<ProductQuickEditScreen />);

    expect(stockInput()).toHaveProperty('value', '7');
    expect(priceInput()).toHaveProperty('value', '5');
  });

  it('shows the saved price until the reload brings the newest one', async () => {
    const { rerender } = render(<ProductQuickEditScreen />);
    fireEvent.change(priceInput(), { target: { value: '5' } });
    await save(1);
    expect(priceInput()).toHaveProperty('value', '5');

    menu.items = [{ id: '5', name: 'Latte', salePrice: 6, stock: 9 }];
    rerender(<ProductQuickEditScreen />);
    expect(priceInput()).toHaveProperty('value', '6');
    expect(stockInput()).toHaveProperty('value', '9');
  });

  it('sends only the availability when only that was changed', async () => {
    render(<ProductQuickEditScreen />);
    fireEvent.click(screen.getByRole('checkbox'));

    expect(await save(1)).toEqual({ isActive: false });
  });

  it('drops a value that was typed and set back, so a sale still shows', async () => {
    const { rerender } = render(<ProductQuickEditScreen />);
    fireEvent.change(stockInput(), { target: { value: '1' } });
    fireEvent.change(stockInput(), { target: { value: '10' } });
    fireEvent.click(screen.getByRole('checkbox'));
    fireEvent.click(screen.getByRole('checkbox'));

    menu.items = [{ id: '5', name: 'Latte', salePrice: 4, stock: 7, isActive: false }];
    rerender(<ProductQuickEditScreen />);
    expect(stockInput()).toHaveProperty('value', '7');
    expect(screen.getByRole('checkbox')).toHaveProperty('checked', false);

    fireEvent.change(priceInput(), { target: { value: '5' } });
    expect(await save(1)).toEqual({ salePrice: 5 });
  });

  // The server leaves a stock of 0 out of its answer.
  it('reads a missing stock of a tracked item as 0, so a delivery stays', async () => {
    const latte = { id: '5', name: 'Latte', salePrice: 4, trackInventory: true };
    menu.items = [latte];
    const { rerender } = render(<ProductQuickEditScreen />);
    expect(stockInput()).toHaveProperty('value', '0');
    fireEvent.change(stockInput(), { target: { value: '5' } });
    fireEvent.change(stockInput(), { target: { value: '0' } });

    menu.items = [{ ...latte, stock: 12 }];
    rerender(<ProductQuickEditScreen />);
    expect(stockInput()).toHaveProperty('value', '12');

    fireEvent.change(priceInput(), { target: { value: '5' } });
    expect(await save(1)).toEqual({ salePrice: 5 });
  });

  it('shows no stock for an item that is not tracked', async () => {
    menu.items = [{ id: '5', name: 'Latte', salePrice: 4, trackInventory: false }];
    render(<ProductQuickEditScreen />);
    expect(stockInput()).toHaveProperty('value', '');

    fireEvent.change(priceInput(), { target: { value: '5' } });
    expect(await save(1)).toEqual({ salePrice: 5 });
  });

  it('refuses an emptied price and still takes a typed 0', async () => {
    render(<ProductQuickEditScreen />);
    fireEvent.change(priceInput(), { target: { value: '' } });
    expect(priceInput()).toHaveProperty('value', '');
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() =>
      expect(toastMock.error).toHaveBeenCalledWith('Enter a valid price before saving.')
    );
    expect(updateMenuItem).not.toHaveBeenCalled();

    fireEvent.change(priceInput(), { target: { value: '0' } });
    expect(await save(1)).toEqual({ salePrice: 0 });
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
