import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { resetBusinessContextForTests } from '@voxire/api';
import { useUserStore } from '../../../../shared/stores/userStore';
import { useSettings } from './settings';

function makeToken(businessId: number): string {
  const header = btoa(JSON.stringify({ alg: 'HS256', typ: 'JWT' }));
  const payload = btoa(JSON.stringify({ business_id: businessId, user_id: 1 }));
  return `${header}.${payload}.sig`;
}

function setBusinessCookie(businessId: number | null): void {
  resetBusinessContextForTests();
  if (businessId === null) {
    document.cookie = 'token=; expires=Thu, 01 Jan 1970 00:00:00 GMT; path=/';
    return;
  }
  document.cookie = `token=${encodeURIComponent(makeToken(businessId))}; path=/`;
}

describe('Finance settings business isolation', () => {
  beforeEach(() => {
    localStorage.clear();
    setBusinessCookie(null);
    useUserStore.getState().logout();
  });

  afterEach(() => {
    localStorage.clear();
    setBusinessCookie(null);
    useUserStore.getState().logout();
  });

  it('restores each business preferences from its token-keyed storage without copying them across businesses', () => {
    setBusinessCookie(901);
    useUserStore.getState().setUser({ businessId: 901 });
    useSettings.getState().setSetting('companyName', 'Company A');
    useSettings.getState().setSetting('currency', 'EUR');

    setBusinessCookie(902);
    useUserStore.getState().setUser({ businessId: 902 });
    expect(useSettings.getState().companyName).toBe('');
    expect(useSettings.getState().currency).toBe('USD');

    useSettings.getState().setSetting('companyName', 'Company B');

    setBusinessCookie(901);
    useUserStore.getState().setUser({ businessId: 901 });
    expect(useSettings.getState().companyName).toBe('Company A');
    expect(useSettings.getState().currency).toBe('EUR');

    setBusinessCookie(902);
    useUserStore.getState().setUser({ businessId: 902 });
    expect(useSettings.getState().companyName).toBe('Company B');

    setBusinessCookie(null);
    useUserStore.getState().logout();
    expect(useSettings.getState().companyName).toBe('');

    // Without a token, writes are ignored instead of falling back to an unkeyed key.
    useSettings.getState().setSetting('companyName', 'Unscoped');
    expect(localStorage.getItem('rtylr-finance-settings')).toBeNull();
    expect(localStorage.getItem('rtylr-finance-settings:none')).toBeNull();
  });
});
