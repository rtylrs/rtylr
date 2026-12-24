import React from 'react';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiError } from '@voxire/voxie/pos/orders/v1/client';
import type { ListOrdersRequest, Order } from '@voxire/voxie/pos/orders/v1/types';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import { switchLanguage } from '../../test/i18n';

const client = vi.hoisted(() => ({
  listOrders: vi.fn(),
  setOrderDriver: vi.fn(),
  listRegisterStaff: vi.fn(),
}));
const toastMock = vi.hoisted(() => ({ success: vi.fn(), error: vi.fn() }));

vi.mock('sonner', () => ({ toast: toastMock }));
vi.mock('@voxire/config', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/config')>()),
  useFeatureFlag: () => false,
}));
vi.mock('@voxire/api', async (original) => ({
  ...(await original<typeof import('@voxire/api')>()),
  createOneKitClient: () => client,
}));
vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));

import OrdersScreen from './index';

function order(id: string, extra: Partial<Order> = {}): Order {
  return {
    id,
    sessionId: '0',
    orderNumber: `ORD-20261224-${id.padStart(4, '0')}`,
    type: 'delivery',
    status: 'pending',
    paymentStatus: 'unpaid',
    locationId: '3',
    total: 12,
    createdAt: '2026-12-24T10:00:00Z',
    items: [],
    ...extra,
  };
}

function show(...orders: Order[]) {
  client.listOrders.mockImplementation(async (req: ListOrdersRequest) => {
    const matched = orders.filter((o) => String(req.status).split(',').includes(String(o.status)));
    return { orders: matched, total: matched.length, hasMore: false };
  });
  render(
    <MemoryRouter>
      <OrdersScreen />
    </MemoryRouter>
  );
}

async function openPicker(name: string | RegExp = 'Pick the driver for order #4') {
  fireEvent.click(await screen.findByRole('button', { name }));
  return screen.findByRole('dialog');
}

const save = () => screen.getByRole('button', { name: 'Save' });

describe('the driver of a delivery order', () => {
  beforeEach(() => {
    Object.values(client).forEach((mock) => mock.mockReset());
    toastMock.success.mockReset();
    client.listRegisterStaff.mockResolvedValue({
      staff: [
        { userId: '8', name: 'Rami' },
        { userId: '9', name: 'Sara' },
      ],
      hasMore: false,
    });
    act(() => useOfflineQueueStore.getState().setOnline(true));
  });
  afterEach(cleanup);

  it('picks a driver from the staff of the order location and shows who it is', async () => {
    client.setOrderDriver.mockResolvedValue({ driverUserId: '8', driverName: 'Rami' });
    show(order('4'));
    const dialog = await openPicker();
    expect(client.listRegisterStaff.mock.calls[0][0]).toMatchObject({ locationId: '3' });
    expect(save()).toHaveProperty('disabled', true);
    fireEvent.click(await within(dialog).findByRole('radio', { name: 'Rami' }));
    fireEvent.click(save());

    expect(await screen.findByText('Driver: Rami')).toBeTruthy();
    expect(client.setOrderDriver).toHaveBeenCalledWith({ orderId: '4', driverUserId: '8' });
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(toastMock.success).toHaveBeenCalledWith('Rami takes order #4');
  });

  it('clears the driver', async () => {
    client.setOrderDriver.mockResolvedValue({});
    show(order('4', { driverUserId: '8', driverName: 'Rami' }));
    const dialog = await openPicker('Change the driver for order #4');
    expect(within(dialog).getByText('Driver now: Rami')).toBeTruthy();
    fireEvent.click(await within(dialog).findByRole('radio', { name: 'No driver' }));
    fireEvent.click(save());
    expect(await screen.findByText('No driver yet')).toBeTruthy();
    expect(client.setOrderDriver).toHaveBeenCalledWith({ orderId: '4', driverUserId: '0' });
  });

  it('is offered only on an unpaid delivery order with a location', async () => {
    show(
      order('4', { type: 'takeaway' }),
      order('5', { paymentStatus: 'paid' }),
      order('6', { locationId: '0' })
    );
    expect(
      await screen.findByText('This order has no location, so it cannot have a driver.')
    ).toBeTruthy();
    expect(screen.queryByRole('button', { name: /driver for order/ })).toBeNull();
  });

  it('keeps the choice and says so when the save fails, then saves on a retry', async () => {
    client.setOrderDriver
      .mockRejectedValueOnce(new TypeError('Failed to fetch'))
      .mockResolvedValueOnce({ driverUserId: '9', driverName: 'Sara' });
    show(order('4'));
    const dialog = await openPicker();
    fireEvent.click(await within(dialog).findByRole('radio', { name: 'Sara' }));
    fireEvent.click(save());
    expect((await within(dialog).findByRole('alert')).textContent).toMatch(/could not be confirmed/);
    expect(within(dialog).getByRole('radio', { name: 'Sara' })).toHaveProperty('checked', true);
    expect(screen.queryByText('Driver: Sara')).toBeNull();
    fireEvent.click(save());
    expect(await screen.findByText('Driver: Sara')).toBeTruthy();
  });

  it('reloads the orders on close when it cannot tell whether the save went through', async () => {
    client.setOrderDriver
      .mockRejectedValueOnce(new ApiError(409, 'The driver cannot change'))
      .mockRejectedValueOnce(new TypeError('Failed to fetch'));
    show(order('4'));
    const dialog = await openPicker();
    fireEvent.click(await within(dialog).findByRole('radio', { name: 'Sara' }));
    fireEvent.click(save());
    await within(dialog).findByText(/was paid, cancelled or changed/);
    fireEvent.click(save());
    await within(dialog).findByText(/could not be confirmed/);
    const reads = client.listOrders.mock.calls.length;
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    await waitFor(() => expect(client.listOrders.mock.calls.length).toBeGreaterThan(reads));
  });

  it.each([
    [401, /Sign in again to see the staff list/],
    [403, /You cannot see the staff of this order's location\. Ask a manager/],
  ])('offers no retry when the staff list is refused with %i', async (status, text) => {
    client.listRegisterStaff.mockReset();
    client.listRegisterStaff.mockRejectedValue(new ApiError(status, 'Refused'));
    show(order('4'));
    const dialog = await openPicker();
    expect((await within(dialog).findByRole('alert')).textContent).toMatch(text);
    expect(within(dialog).queryByRole('button', { name: 'Try again' })).toBeNull();
  });

  it('explains a refusal in the cashier language and reloads the orders on close', async () => {
    await switchLanguage('ar');
    client.setOrderDriver.mockRejectedValue(new ApiError(409, 'The driver cannot change'));
    show(order('4'));
    const dialog = await openPicker(/اختر سائق الطلب/);
    fireEvent.click(await within(dialog).findByRole('radio', { name: 'Rami' }));
    fireEvent.click(screen.getByRole('button', { name: 'حفظ' }));
    expect((await within(dialog).findByRole('alert')).textContent).toMatch(/دُفع هذا الطلب/);
    const reads = client.listOrders.mock.calls.length;
    fireEvent.click(screen.getByRole('button', { name: 'إلغاء' }));
    await waitFor(() => expect(client.listOrders.mock.calls.length).toBeGreaterThan(reads));
  });

  it('says it is offline and does not send anything', async () => {
    show(order('4'));
    await screen.findByText('No driver yet');
    act(() => useOfflineQueueStore.getState().setOnline(false));
    const dialog = await openPicker();
    expect(within(dialog).getByRole('alert').textContent).toMatch(/You are offline/);
    expect(client.listRegisterStaff).not.toHaveBeenCalled();
    expect(save()).toHaveProperty('disabled', true);
    act(() => useOfflineQueueStore.getState().setOnline(true));
    expect(await within(dialog).findByRole('radio', { name: 'Rami' })).toBeTruthy();
  });

  it('offers another try when the staff list cannot be read', async () => {
    client.listRegisterStaff.mockReset();
    client.listRegisterStaff
      .mockRejectedValueOnce(new ApiError(500, 'Failed to list staff'))
      .mockResolvedValueOnce({ staff: [{ userId: '8', name: 'Rami' }] });
    show(order('4'));
    const dialog = await openPicker();
    expect((await within(dialog).findByRole('alert')).textContent).toMatch(/could not be loaded/);
    fireEvent.click(within(dialog).getByRole('button', { name: 'Try again' }));
    expect(await within(dialog).findByRole('radio', { name: 'Rami' })).toBeTruthy();
  });
});
