import { signInForClose } from './closeTestIdentity';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { useTillCurrencyStore } from '../../shared/stores/tillCurrencyStore';

const getSessionCash = vi.hoisted(() => vi.fn());
vi.mock('@voxire/api', async (original) => ({ ...(await original<typeof import('@voxire/api')>()), createOneKitClient: () => ({ getSessionCash }) }));

import { fetchSessionCash } from './sessionCash';

describe('fetchSessionCash', () => {
  beforeEach(() => {
    signInForClose(7);
    getSessionCash.mockReset();
    useTillCurrencyStore.setState({ drawerCurrency: null });
  });

  it("remembers the session's currency for when the session can no longer be read", async () => {
    getSessionCash.mockResolvedValue({ cash: { currency: ' lbp ', expectedCash: 895000 } });

    const cash = await fetchSessionCash(async () => 7);

    expect(getSessionCash).toHaveBeenCalledWith({ id: '7' });
    expect(cash.currency).toBe('LBP');
    expect(useTillCurrencyStore.getState().drawerCurrency).toBe('LBP');
  });

  it('ignores an old response after the drawer changes and returns', async () => {
    getSessionCash.mockImplementationOnce(async () => {
      signInForClose(8);
      signInForClose(7);
      return { cash: { currency: 'EUR', expectedCash: 75 } };
    });
    await expect(fetchSessionCash(async () => 7)).rejects.toThrow();
    expect(useTillCurrencyStore.getState().drawerCurrency).toBeNull();
  });

  it('keeps the remembered currency when the read fails', async () => {
    useTillCurrencyStore.setState({ drawerCurrency: 'KWD' });
    getSessionCash.mockRejectedValue(new TypeError('Failed to fetch'));

    await expect(fetchSessionCash(async () => 7)).rejects.toThrow('Failed to fetch');
    expect(useTillCurrencyStore.getState().drawerCurrency).toBe('KWD');
  });
});
