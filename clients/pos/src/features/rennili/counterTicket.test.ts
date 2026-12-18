import { beforeEach, describe, expect, it, vi } from 'vitest';

const openOrderTicket = vi.hoisted(() => vi.fn());

vi.mock('@voxire/api', async (original) => ({
  ...(await original<typeof import('@voxire/api')>()),
  createOneKitClient: () => ({ openOrderTicket }),
}));

import { isCounterTicketOrder, openCounterTicket } from './counterTicket';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';

const apiError = (statusCode: number, code: string) =>
  Object.assign(new Error(code), { statusCode, code });

beforeEach(() => {
  openOrderTicket.mockReset();
  useOfflineQueueStore.setState({ online: true });
});

describe('openCounterTicket', () => {
  it('resolves to the Rennili ticket URL and asks once per order', async () => {
    openOrderTicket.mockResolvedValue({ publicToken: 'tok-1', ticket: { id: '9' } });

    await expect(openCounterTicket(101)).resolves.toBe('https://rennili.rtylr.com/t/tok-1');
    await expect(openCounterTicket('101')).resolves.toBe('https://rennili.rtylr.com/t/tok-1');

    expect(openOrderTicket).toHaveBeenCalledTimes(1);
    expect(openOrderTicket).toHaveBeenCalledWith({ orderId: '101' });
  });

  it('resolves to null when the venue has counter order QRs off, and does not ask again', async () => {
    openOrderTicket.mockRejectedValue(apiError(409, 'counter_orders_off'));

    await expect(openCounterTicket(102)).resolves.toBeNull();
    await expect(openCounterTicket(102)).resolves.toBeNull();

    expect(openOrderTicket).toHaveBeenCalledTimes(1);
  });

  it('resolves to null when the cashier lacks the order permission', async () => {
    openOrderTicket.mockRejectedValue(apiError(403, 'forbidden'));

    await expect(openCounterTicket(103)).resolves.toBeNull();
  });

  it('skips the request while the terminal is offline', async () => {
    useOfflineQueueStore.setState({ online: false });

    await expect(openCounterTicket(104)).resolves.toBeNull();
    expect(openOrderTicket).not.toHaveBeenCalled();
  });

  it('retries after a transient failure', async () => {
    openOrderTicket
      .mockRejectedValueOnce(new TypeError('Failed to fetch'))
      .mockResolvedValueOnce({ publicToken: 'tok-5' });

    await expect(openCounterTicket(105)).resolves.toBeNull();
    await expect(openCounterTicket(105)).resolves.toBe('https://rennili.rtylr.com/t/tok-5');
    expect(openOrderTicket).toHaveBeenCalledTimes(2);
  });
});

describe('isCounterTicketOrder', () => {
  it.each([
    ['takeaway', null, true],
    ['dine_in', null, true],
    ['dine_in', 7, false],
    ['delivery', null, false],
    ['online', null, false],
  ] as const)('%s at table %s -> %s', (orderType, tableId, eligible) => {
    expect(isCounterTicketOrder(orderType, tableId)).toBe(eligible);
  });
});
