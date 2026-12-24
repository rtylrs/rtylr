import React from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import {
  WORKSPACE_SESSION_EVENT_KEY,
  capturePinnedBusinessId,
  hasBusinessMismatch,
  resetBusinessContextForTests,
  startWorkspaceSessionWatcher,
} from '@voxire/api';
import { useCaretStore, useChatsStore } from '@voxire/caret';
import { queryClient } from '../lib/react-query';
import { useBusinessStore } from '../stores/businessStore';
import { useConfigStore } from '../stores/configStore';
import { useMenuStore } from '../stores/menuStore';
import { useUserStore } from '../stores/userStore';
import { useHRConfigStore } from '../../modules/hr/shared/stores/hrConfigStore';
import { useHRSetupStore } from '../../modules/hr/shared/stores/hrSetupStore';
import { useLeadFilters } from '../../modules/crm/features/sales/data/leadFilters';
import {
  TIME_SETTINGS_STORAGE_KEY,
  useTimeSettingsStore,
} from '../../modules/flow/shared/stores/timeSettingsStore';

const signOutMock = vi.hoisted(() => vi.fn());
const disablePushMock = vi.hoisted(() => vi.fn(async () => undefined));
const updateBusinessMock = vi.hoisted(() => ({ mutateAsync: vi.fn(), isPending: false }));
const setSlugMock = vi.hoisted(() => ({ mutateAsync: vi.fn(), isPending: false }));
const getConfigMock = vi.hoisted(() => vi.fn());

vi.mock('@voxire/auth', async (importOriginal) => {
  const actual = await importOriginal<typeof import('@voxire/auth')>();
  return {
    ...actual,
    signOut: signOutMock,
  };
});

vi.mock('../notifications/push', () => ({
  disablePushBeforeSignOut: disablePushMock,
}));

vi.mock('../lib/clients', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../lib/clients')>();
  return {
    ...actual,
    configClient: {
      ...actual.configClient,
      getConfig: getConfigMock,
    },
  };
});

vi.mock('../hooks/queries/useBusiness', () => ({
  useUpdateBusiness: () => updateBusinessMock,
  useSetBusinessSlug: () => setSlugMock,
}));

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}));

vi.mock('@voxire/components', () => ({
  HelmetContainer: () => null,
}));

vi.mock('motion/react', () => ({
  motion: {
    div: (props: React.ComponentProps<'div'>) => <div {...props} />,
  },
  AnimatePresence: ({ children }: { children?: React.ReactNode }) => <>{children}</>,
}));

import { signOutPortal, switchPortalWorkspace } from './workspaceSession';
import { loadBusinessConfig } from './loadBusinessConfig';
import General from '../../features/settings/Settings/components/General/General';

function makeJwt(businessId: number, userId = 1): string {
  const payload = btoa(JSON.stringify({ user_id: userId, business_id: businessId }))
    .replace(/\+/g, '-')
    .replace(/\//g, '_')
    .replace(/=+$/, '');
  return `eyJhbGciOiJub25lIn0.${payload}.sig-${businessId}`;
}

function setTokenCookie(token: string): void {
  document.cookie = `token=${token}; path=/`;
}

function clearTokenCookie(): void {
  document.cookie = 'token=; Expires=Thu, 01 Jan 1970 00:00:00 GMT; Max-Age=0; path=/';
}

describe('Portal workspace switch, sign-out, cross-tab sync, and two-business isolation', () => {
  beforeEach(() => {
    localStorage.clear();
    sessionStorage.clear();
    clearTokenCookie();
    resetBusinessContextForTests();
    queryClient.clear();
    useBusinessStore.getState().reset();
    useConfigStore.getState().reset();
    useMenuStore.setState({
      id: null,
      items: [],
      allMenus: [],
      activeMenuId: null,
      status: 'idle',
    });
    useHRConfigStore.getState().clearConfig();
    useHRSetupStore.getState().reset();
    useLeadFilters.getState().reset();
    useChatsStore.getState().clear();
    useUserStore.getState().logout();
    vi.clearAllMocks();
  });

  afterEach(() => {
    localStorage.clear();
    sessionStorage.clear();
    clearTokenCookie();
    resetBusinessContextForTests();
    queryClient.clear();
  });

  it('switchPortalWorkspace clears query cache and every store, swaps token cookie, and notifies other tabs', () => {
    const tokenA = makeJwt(101);
    const tokenB = makeJwt(202);
    setTokenCookie(tokenA);

    queryClient.setQueryData(['customers'], [{ id: 'a-1', name: 'Alice from A' }]);
    useBusinessStore.getState().setBusinessType('cafe');
    useConfigStore.getState().setWebsiteData({ siteName: 'Roastery A', slug: 'roastery-a' });
    useMenuStore.getState().setId('menu-a');
    useHRSetupStore.getState().setCurrentStepIndex(3);
    useLeadFilters.getState().setFilters({ search: 'enterprise-a' });
    useChatsStore.getState().setActiveChat('chat-a-1');
    useCaretStore.getState().open();

    switchPortalWorkspace(tokenB, { reload: false });

    expect(queryClient.getQueryData(['customers'])).toBeUndefined();
    expect(useBusinessStore.getState().businessType).toBeNull();
    expect(useConfigStore.getState().websiteData).toBeNull();
    expect(useMenuStore.getState().id).toBeNull();
    expect(useHRSetupStore.getState().currentStepIndex).toBe(0);
    expect(useLeadFilters.getState().filters.search).toBe('');
    expect(useChatsStore.getState().activeChatId).toBeNull();
    expect(document.cookie).toContain(`token=${tokenB}`);

    // Cross-tab signal was written with the destination business id.
    const signal = JSON.parse(localStorage.getItem(WORKSPACE_SESSION_EVENT_KEY) ?? '{}');
    expect(signal).toMatchObject({ kind: 'business_switched', nextBusinessId: '202' });
  });

  it.each<[string, string | null]>([
    ['someone else signed in', makeJwt(101, 2)],
    ['the person signed out', null],
  ])('does not switch when %s while the switch was under way', (_, current) => {
    const reload = vi.spyOn(window.location, 'reload').mockImplementation(() => undefined);
    if (current) setTokenCookie(current);

    expect(switchPortalWorkspace(makeJwt(202, 1), { reload: false })).toBe(false);

    const tokens = document.cookie.split('; ').filter((one) => /^token=./.test(one));
    expect(tokens).toEqual(current ? [`token=${current}`] : []);
    expect(localStorage.getItem(WORKSPACE_SESSION_EVENT_KEY)).toBeNull();
    expect(reload).toHaveBeenCalledOnce();
    reload.mockRestore();
  });

  it('signOutPortal removes every business-data key (including drafts, filters, timers) while keeping device prefs', async () => {
    setTokenCookie(makeJwt(101));
    queryClient.setQueryData(['orders'], [{ id: 'ord-a' }]);

    // Business-data keys across localStorage and sessionStorage
    localStorage.setItem('config-store:101', '{"state":{"websiteData":{"siteName":"Biz A"}}}');
    localStorage.setItem('business-store:101', '{"state":{"businessType":"cafe"}}');
    localStorage.setItem('caret-session:101', '{"state":{"tabs":[]}}');
    localStorage.setItem('caret-chats:101', '{"state":{"recent":[]}}');
    localStorage.setItem('rtylr:hr:active-timer:101', '{"startedAt":1,"description":"Work"}');
    localStorage.setItem('rtylr:hr:setup:101', '{"state":{"currentStepIndex":2}}');
    localStorage.setItem(`${TIME_SETTINGS_STORAGE_KEY}:101`, '{"state":{"weekStart":"sunday"}}');
    localStorage.setItem('draft:invoice:101', '{"notes":"secret draft"}');
    sessionStorage.setItem('crm-sales-lead-filters:101', '{"state":{"filters":{"search":"vip"}}}');
    sessionStorage.setItem('flow:filters:my-tasks:101', '{"status":["todo"]}');

    // Pure device preferences that should survive sign-out
    localStorage.setItem('portal-theme', 'dark');
    localStorage.setItem('i18nextLng', 'fr');
    localStorage.setItem('rtylr-consent', 'accepted');

    await signOutPortal('dash');

    expect(disablePushMock).toHaveBeenCalledOnce();
    expect(signOutMock).toHaveBeenCalledWith('dash');
    expect(queryClient.getQueryData(['orders'])).toBeUndefined();

    // Every business key in localStorage and sessionStorage is gone.
    expect(localStorage.getItem('config-store:101')).toBeNull();
    expect(localStorage.getItem('business-store:101')).toBeNull();
    expect(localStorage.getItem('caret-session:101')).toBeNull();
    expect(localStorage.getItem('caret-chats:101')).toBeNull();
    expect(localStorage.getItem('rtylr:hr:active-timer:101')).toBeNull();
    expect(localStorage.getItem('rtylr:hr:setup:101')).toBeNull();
    expect(localStorage.getItem(`${TIME_SETTINGS_STORAGE_KEY}:101`)).toBeNull();
    expect(localStorage.getItem('draft:invoice:101')).toBeNull();
    expect(sessionStorage.length).toBe(0);

    // Device preferences remain intact.
    expect(localStorage.getItem('portal-theme')).toBe('dark');
    expect(localStorage.getItem('i18nextLng')).toBe('fr');
    expect(localStorage.getItem('rtylr-consent')).toBe('accepted');
  });

  it('stops an open Business A tab immediately when another tab switches to Business B or signs out', () => {
    const tokenA = makeJwt(101);
    setTokenCookie(tokenA);
    capturePinnedBusinessId(tokenA);

    const stop = startWorkspaceSessionWatcher({ pollIntervalMs: 60_000 });
    try {
      expect(hasBusinessMismatch()).toBe(false);

      // Simulate another tab writing the switch signal to localStorage.
      window.dispatchEvent(
        new StorageEvent('storage', {
          key: WORKSPACE_SESSION_EVENT_KEY,
          newValue: JSON.stringify({
            kind: 'business_switched',
            nextBusinessId: '202',
            at: Date.now(),
          }),
        })
      );
      expect(hasBusinessMismatch()).toBe(true);
    } finally {
      stop();
    }

    // Same for sign-out from another tab.
    resetBusinessContextForTests();
    setTokenCookie(tokenA);
    capturePinnedBusinessId(tokenA);
    const stop2 = startWorkspaceSessionWatcher({ pollIntervalMs: 60_000 });
    try {
      window.dispatchEvent(
        new StorageEvent('storage', {
          key: WORKSPACE_SESSION_EVENT_KEY,
          newValue: JSON.stringify({
            kind: 'signed_out',
            nextBusinessId: null,
            at: Date.now(),
          }),
        })
      );
      expect(hasBusinessMismatch()).toBe(true);
    } finally {
      stop2();
    }
  });

  it('keys config, business, HR setup, time settings, Caret, and CRM lead filter stores by token business', async () => {
    setTokenCookie(makeJwt(101));
    useBusinessStore.getState().setBusinessType('cafe');
    useConfigStore.getState().setWebsiteData({ siteName: 'Roastery A', slug: 'roastery-a' });
    useHRSetupStore.getState().setCurrentStepIndex(4);
    useTimeSettingsStore.getState().setWeekStart('sunday');
    useLeadFilters.getState().setFilters({ search: 'lead-a' });
    useChatsStore.getState().setActiveChat('chat-a');
    useCaretStore.getState().open();

    expect(localStorage.getItem('config-store:101')).toContain('Roastery A');
    expect(localStorage.getItem('business-store:101')).toContain('cafe');
    expect(localStorage.getItem('rtylr:hr:setup:101')).toContain('4');
    expect(localStorage.getItem(`${TIME_SETTINGS_STORAGE_KEY}:101`)).toContain('sunday');
    expect(localStorage.getItem('caret-chats:101')).toContain('chat-a');
    expect(localStorage.getItem('caret-session:101')).not.toBeNull();
    expect(sessionStorage.getItem('crm-sales-lead-filters:101')).toContain('lead-a');

    // No unkeyed copies exist.
    expect(localStorage.getItem('config-store')).toBeNull();
    expect(localStorage.getItem('business-store')).toBeNull();
    expect(localStorage.getItem('rtylr:hr:setup')).toBeNull();
    expect(localStorage.getItem(TIME_SETTINGS_STORAGE_KEY)).toBeNull();
    expect(localStorage.getItem('caret-chats')).toBeNull();
    expect(localStorage.getItem('caret-session')).toBeNull();
    expect(sessionStorage.getItem('crm-sales-lead-filters')).toBeNull();

    // Rehydrating under Business B does NOT read Business A's data.
    setTokenCookie(makeJwt(202));
    useBusinessStore.setState({ businessType: null, businessPreferences: {} });
    useConfigStore.getState().reset();
    await useBusinessStore.persist.rehydrate();
    await useConfigStore.persist.rehydrate();

    expect(useBusinessStore.getState().businessType).toBeNull();
    expect(useConfigStore.getState().websiteData).toBeNull();
  });

  it('General settings refuses to prefill Business A data or save onto Business B when getConfig fails', async () => {
    // Business A loaded its config earlier.
    setTokenCookie(makeJwt(101));
    getConfigMock.mockResolvedValueOnce({
      business: { name: 'Roastery A', email: 'a@roastery.test', slug: 'roastery-a' },
      maintenance: false,
    });
    expect(await loadBusinessConfig('101')).toBe(true);
    expect(useConfigStore.getState().websiteData?.siteName).toBe('Roastery A');

    // User switches to Business B and getConfig fails.
    setTokenCookie(makeJwt(202));
    useUserStore.setState({
      user: {
        id: 1,
        email: 'owner@example.test',
        fullName: 'Owner',
        businessId: 202,
        businessName: 'Bakery B',
      } as never,
    });
    getConfigMock.mockRejectedValueOnce(new Error('503 unavailable'));
    expect(await loadBusinessConfig('202')).toBe(false);

    const { container } = render(<General />);

    // Error alert is shown and Business A's name/email/slug are NOT prefilled.
    expect(screen.getByRole('alert')).toHaveTextContent('settings.general.configLoadError');
    const nameInput = container.querySelector('input[name="companyName"]') as HTMLInputElement;
    expect(nameInput).toBeTruthy();
    expect(nameInput.value).toBe('');
    expect(nameInput.value).not.toContain('Roastery A');

    // Attempting to type and save is blocked while config failed to load.
    fireEvent.change(nameInput, { target: { value: 'Accidental Write' } });
    const saveBtn = screen.getByRole('button', { name: 'common.saveChanges' });
    expect(saveBtn).toBeDisabled();
    fireEvent.click(saveBtn);
    expect(updateBusinessMock.mutateAsync).not.toHaveBeenCalled();

    // Retrying succeeds and loads Business B's real settings.
    getConfigMock.mockResolvedValueOnce({
      business: { name: 'Bakery B', email: 'b@bakery.test', slug: 'bakery-b' },
      maintenance: false,
    });
    fireEvent.click(screen.getByRole('button', { name: 'settings.general.configRetry' }));

    await waitFor(() => {
      expect(screen.queryByText('settings.general.configLoadError')).not.toBeInTheDocument();
    });
    expect((container.querySelector('input[name="companyName"]') as HTMLInputElement).value).toBe(
      'Bakery B'
    );
  });
});
