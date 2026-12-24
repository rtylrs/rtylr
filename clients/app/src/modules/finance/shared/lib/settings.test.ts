import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { useUserStore } from '../../../../shared/stores/userStore';
import { FINANCE_SETTINGS_DEFAULTS, useSettings } from './settings';

const BUSINESS_A = { ...FINANCE_SETTINGS_DEFAULTS, companyName: 'Company A', currency: 'LBP' };

describe('Finance settings business isolation', () => {
  beforeEach(() => {
    localStorage.clear();
    useUserStore.getState().logout();
  });

  afterEach(() => {
    localStorage.clear();
    useUserStore.getState().logout();
  });

  it('drops one business settings as soon as another business is signed in', () => {
    useUserStore.getState().setUser({ businessId: 901 });
    useSettings.getState().apply('901', BUSINESS_A);
    expect(useSettings.getState()).toMatchObject({
      companyName: 'Company A',
      currency: 'LBP',
      loadedFor: '901',
    });

    useUserStore.getState().setUser({ businessId: 902 });
    expect(useSettings.getState()).toMatchObject({
      companyName: '',
      currency: 'USD',
      loadedFor: null,
    });

    useUserStore.getState().logout();
    expect(useSettings.getState().loadedFor).toBeNull();
  });

  it('keeps nothing in this browser', () => {
    useUserStore.getState().setUser({ businessId: 901 });
    useSettings.getState().apply('901', BUSINESS_A);

    const keys = Object.keys(localStorage);
    expect(keys.filter((key) => key.startsWith('rtylr-finance-settings'))).toEqual([]);
  });
});
