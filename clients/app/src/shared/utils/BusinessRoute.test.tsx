import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import path from 'node:path';
import React from 'react';
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { initTestI18nFrom } from '../../../test/i18nTestInstance';
import { BusinessRoute, type StandaloneSurface } from './BusinessRoute';
import { useUserStore } from '../stores/userStore';

const mockGetMe = vi.fn();
const mockGetConfig = vi.fn();
const requestAccess = vi.hoisted(() => vi.fn());
const routerState = vi.hoisted(() => ({ pathname: '/', routeId: '' }));

// The avatar welcome has its own suite; here it would need a query client.
vi.mock('../avatar/FirstLoginAvatarPrompt', () => ({ FirstLoginAvatarPrompt: () => null }));
vi.mock('../lib/clients', () => ({
  userClient: { getMe: (...args: unknown[]) => mockGetMe(...args) },
  configClient: { getConfig: (...args: unknown[]) => mockGetConfig(...args) },
  accessClient: { requestAccess },
}));

vi.mock('../../shell/PortalShell', () => ({
  default: ({ children }: React.PropsWithChildren) => (
    <div data-testid="portal-shell">{children}</div>
  ),
}));

vi.mock('@voxire/ui', () => ({ Avatar: () => <div data-testid="avatar" /> }));

vi.mock('@tanstack/react-router', () => ({
  Link: ({ to, children }: React.PropsWithChildren<{ to: string }>) => <a href={to}>{children}</a>,
  Outlet: () => <div data-testid="outlet">Outlet Content</div>,
  useRouterState: ({
    select,
  }: {
    select?: (s: { location: { pathname: string }; matches: { routeId: string }[] }) => string;
  } = {}) =>
    select
      ? select({
          location: { pathname: routerState.pathname },
          matches: [{ routeId: routerState.routeId }],
        })
      : routerState.pathname,
}));

vi.mock('../../features/onboarding/CreateBusinessOnboarding', () => ({
  default: () => <div data-testid="onboarding">Create Business Onboarding</div>,
}));

type AppGrant = {
  appId: string;
  permissions: string[];
};

function accessDocument(
  options: {
    isOwner?: boolean;
    isAdmin?: boolean;
    dashPermissions?: string[];
    appGrants?: AppGrant[];
  } = {}
): Record<string, unknown> {
  const appGrants = options.appGrants ?? [];
  return {
    businessId: '10',
    dashPermissions: options.dashPermissions ?? [],
    subscribedApps: appGrants.map((grant) => grant.appId),
    licenses: [],
    apps: appGrants.map((grant) => ({
      appId: grant.appId,
      licensed: true,
      hasAccess: true,
      permissions: grant.permissions,
      permissionScopes: grant.permissions.map((permissionKey) => ({ permissionKey })),
      sources: ['explicit'],
    })),
    isOwner: options.isOwner ?? false,
    isAdmin: options.isAdmin ?? false,
    authorizationVersion: 1,
  };
}

describe('BusinessRoute authorization', () => {
  beforeAll(() => initTestI18nFrom(path.resolve(import.meta.dirname, '../../locales')));

  beforeEach(() => {
    vi.clearAllMocks();
    useUserStore.setState({ user: null, token: null });
    document.cookie = 'token=test-token; path=/';
    routerState.pathname = '/';
    routerState.routeId = '';
    mockGetConfig.mockResolvedValue({ business: { name: 'Acme Corp' } });
  });

  it('routes a user without a business into onboarding', async () => {
    mockGetMe.mockResolvedValue({ id: 1, email: 'test@example.com', businessId: 0 });

    render(<BusinessRoute />);

    await waitFor(() => expect(screen.getByTestId('onboarding')).toBeTruthy());
  });

  it('allows the owner to enter Dash', async () => {
    mockGetMe.mockResolvedValue({
      id: 1,
      email: 'owner@example.com',
      businessId: 10,
      effectiveAccess: accessDocument({
        isOwner: true,
        appGrants: [{ appId: 'flow', permissions: ['flow:tasks:view'] }],
      }),
    });

    render(<BusinessRoute />);

    await waitFor(() => expect(screen.getByTestId('outlet')).toBeTruthy());
  });

  it('recovers from a temporary gateway failure before showing the account', async () => {
    mockGetMe.mockRejectedValueOnce({ statusCode: 503 }).mockResolvedValueOnce({
      id: 1,
      businessId: 10,
      effectiveAccess: accessDocument({ isOwner: true }),
    });

    render(<BusinessRoute />);

    expect(screen.queryByTestId('outlet')).toBeNull();
    expect(await screen.findByTestId('outlet')).toBeTruthy();
    expect(mockGetMe).toHaveBeenCalledTimes(2);
  });

  it('ignores a failed check from an earlier mount of the effect', async () => {
    mockGetMe.mockRejectedValueOnce(new Error('stale')).mockResolvedValueOnce({
      id: 1,
      businessId: 10,
      effectiveAccess: accessDocument({ isOwner: true }),
    });
    render(
      <React.StrictMode>
        <BusinessRoute />
      </React.StrictMode>
    );
    expect(await screen.findByTestId('outlet')).toBeTruthy();
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('shows a retryable error instead of cached member restrictions when account loading fails', async () => {
    useUserStore.setState({
      user: { id: 1, email: 'owner@example.com', fullName: 'Cached User', businessId: 10 },
    });
    mockGetMe.mockRejectedValueOnce(new Error('Authorization schema unavailable'));
    mockGetMe.mockResolvedValueOnce({
      id: 1,
      email: 'owner@example.com',
      businessId: 10,
      effectiveAccess: accessDocument({ isOwner: true }),
    });

    render(<BusinessRoute />);

    expect(await screen.findByRole('alert')).toHaveTextContent("Couldn't load your account");
    expect(screen.queryByText(/Welcome/i)).toBeNull();
    expect(screen.queryByTestId('outlet')).toBeNull();
    expect(mockGetConfig).not.toHaveBeenCalled();

    await userEvent.click(screen.getByRole('button', { name: 'Refresh' }));

    await waitFor(() => expect(screen.getByTestId('outlet')).toBeTruthy());
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('shows an account error when a business profile has no valid authorization document', async () => {
    mockGetMe.mockResolvedValue({
      id: 1,
      email: 'owner@example.com',
      businessId: 10,
    });

    render(<BusinessRoute />);

    expect(await screen.findByRole('alert')).toHaveTextContent("Couldn't load your account");
    expect(screen.queryByText(/Welcome/i)).toBeNull();
    expect(screen.queryByTestId('outlet')).toBeNull();
  });

  it('allows the admin to enter Dash without per-page grants', async () => {
    mockGetMe.mockResolvedValue({
      id: 2,
      email: 'admin@example.com',
      businessId: 10,
      effectiveAccess: accessDocument({ isAdmin: true }),
    });
    routerState.pathname = '/team';

    render(<BusinessRoute />);

    await waitFor(() => expect(screen.getByTestId('outlet')).toBeTruthy());
  });

  it('allows a member to open billing with the matching page permission', async () => {
    mockGetMe.mockResolvedValue({
      id: 3,
      email: 'billing@example.com',
      businessId: 10,
      effectiveAccess: accessDocument({ dashPermissions: ['hub:billing:view'] }),
    });
    routerState.pathname = '/settings/billing';

    render(<BusinessRoute />);

    await waitFor(() => expect(screen.getByTestId('outlet')).toBeTruthy());
  });

  it('allows an invite-only member into the invite page without team read permission', async () => {
    mockGetMe.mockResolvedValue({
      id: 3,
      email: 'inviter@example.test',
      businessId: 10,
      effectiveAccess: accessDocument({ dashPermissions: ['hub:team:invite'] }),
    });
    routerState.pathname = '/team/invite';

    render(<BusinessRoute />);

    await waitFor(() => expect(screen.getByTestId('outlet')).toBeTruthy());
  });

  it('allows a member to open a subscribed app page with its permission', async () => {
    mockGetMe.mockResolvedValue({
      id: 4,
      email: 'menu@example.com',
      businessId: 10,
      effectiveAccess: accessDocument({
        appGrants: [{ appId: 'menu', permissions: ['menu:branding:edit'] }],
      }),
    });
    routerState.pathname = '/design';

    render(<BusinessRoute />);

    await waitFor(() => expect(screen.getByTestId('outlet')).toBeTruthy());
  });

  it('allows every active member to enter Portal Home', async () => {
    mockGetMe.mockResolvedValue({
      id: 5,
      email: 'staff@example.com',
      fullName: 'Staff User',
      businessId: 10,
      effectiveAccess: accessDocument(),
    });

    render(<BusinessRoute />);

    await waitFor(() => expect(screen.getByTestId('outlet')).toBeTruthy());
  });

  it('requests HR access only on demand and allows retry after failure', async () => {
    mockGetMe.mockResolvedValue({ id: 6, businessId: 10, effectiveAccess: accessDocument() });
    routerState.pathname = '/hr/attendance';
    routerState.routeId = '/business/hr/attendance';
    requestAccess
      .mockRejectedValueOnce(new Error('offline'))
      .mockResolvedValueOnce({ message: 'OK' });
    const user = userEvent.setup();
    render(<BusinessRoute />);
    const button = await screen.findByRole('button', { name: 'Request access' });
    expect(requestAccess).not.toHaveBeenCalled();
    await user.click(button);
    expect(
      await screen.findByText('Couldn’t send your request. Try again or contact an admin.')
    ).toBeInTheDocument();
    await user.click(button);
    expect(await screen.findByRole('button', { name: 'Requested' })).toBeDisabled();
    expect(requestAccess).toHaveBeenCalledWith({ app: 'hr', roleIds: [], scopes: [] });
    expect(screen.queryByTestId('outlet')).toBeNull();
  });

  it('does not offer HR access to a member who has HR but not that page', async () => {
    mockGetMe.mockResolvedValue({
      id: 6,
      businessId: 10,
      effectiveAccess: accessDocument({
        appGrants: [{ appId: 'hr', permissions: ['hr:time_off:request'] }],
      }),
    });
    routerState.pathname = '/hr/payroll';
    routerState.routeId = '/business/hr/payroll';
    render(<BusinessRoute />);
    expect(
      await screen.findByRole('heading', { name: 'You don’t have access to this page' })
    ).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'Back to Home' })).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Request access' })).toBeNull();
    expect(screen.queryByTestId('outlet')).toBeNull();
  });

  it('offers HR access to a member who only has another app', async () => {
    mockGetMe.mockResolvedValue({
      id: 6,
      businessId: 10,
      effectiveAccess: accessDocument({
        appGrants: [{ appId: 'crm', permissions: ['crm:customers:view'] }],
      }),
    });
    routerState.pathname = '/hr/payroll';
    routerState.routeId = '/business/hr/payroll';
    render(<BusinessRoute />);
    expect(await screen.findByRole('button', { name: 'Request access' })).toBeEnabled();
  });

  it('shows a missing page for the HR catch-all without offering access', async () => {
    mockGetMe.mockResolvedValue({ id: 6, businessId: 10, effectiveAccess: accessDocument() });
    routerState.pathname = '/hr/not-a-page';
    routerState.routeId = '/business/hr/$';
    render(<BusinessRoute />);
    expect(await screen.findByRole('heading', { name: 'Page not found' })).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Request access' })).toBeNull();
    expect(screen.queryByTestId('outlet')).toBeNull();
  });

  it('does not infer owner privileges from a legacy role field', async () => {
    mockGetMe.mockResolvedValue({
      id: 6,
      email: 'stale@example.com',
      fullName: 'Stale Role User',
      businessId: 10,
      role: 'owner',
      effectiveAccess: accessDocument(),
    });

    routerState.pathname = '/team';
    render(<BusinessRoute />);

    await waitFor(() =>
      expect(screen.getByRole('alert')).toHaveTextContent('You don’t have access to this page')
    );
    expect(screen.queryByTestId('outlet')).toBeNull();
  });

  it('allows personal account settings without app permissions', async () => {
    mockGetMe.mockResolvedValue({
      id: 7,
      email: 'staff@example.com',
      businessId: 10,
      effectiveAccess: accessDocument(),
    });
    routerState.pathname = '/settings/account';

    render(<BusinessRoute />);

    await waitFor(() => expect(screen.getByTestId('outlet')).toBeTruthy());
  });

  it('sends an account with an unverified email back to sign-in to verify it', async () => {
    const original = window.location;
    const assigned: string[] = [];
    Object.defineProperty(window, 'location', {
      configurable: true,
      value: {
        hostname: 'localhost',
        pathname: '/crm',
        search: '?tab=deals',
        hash: '',
        get href(): string {
          return 'http://localhost:5175/crm?tab=deals';
        },
        set href(value: string) {
          assigned.push(value);
        },
      },
    });
    try {
      mockGetMe.mockResolvedValue({
        id: '1',
        email: 'new@example.com',
        businessId: '10',
        effectiveAccess: accessDocument({ isOwner: true }),
        provisioningStatus: { emailVerified: false },
      });

      render(<BusinessRoute />);

      await waitFor(() => expect(assigned).toHaveLength(1));
      const target = new URL(assigned[0]);
      expect(target.pathname).toBe('/verify');
      expect(target.searchParams.get('email')).toBe('new@example.com');
      expect(target.searchParams.get('redirect')).toBe('dash');
      expect(target.searchParams.get('returnTo')).toBe('/crm?tab=deals');
      expect(screen.queryByRole('alert')).toBeNull();
      expect(screen.queryByTestId('outlet')).toBeNull();
    } finally {
      Object.defineProperty(window, 'location', { configurable: true, value: original });
    }
  });
});

describe('BusinessRoute when this browser still keeps another person', () => {
  const jwt = (userId: number, businessId: number): string =>
    `eyJhbGciOiJub25lIn0.${btoa(JSON.stringify({ user_id: userId, business_id: businessId })).replace(/=+$/, '')}.sig`;
  const amal = { id: 1, email: 'amal@example.com', fullName: 'Amal', businessId: 10 };
  const basma = { ...amal, id: 2, email: 'basma@example.com', fullName: 'Basma' };
  const original = window.location;
  const reload = vi.fn();
  const unsubscribe = vi.fn(async () => true);

  beforeAll(() => initTestI18nFrom(path.resolve(import.meta.dirname, '../../locales')));

  beforeEach(() => {
    vi.clearAllMocks();
    localStorage.clear();
    sessionStorage.clear();
    routerState.pathname = '/';
    mockGetConfig.mockResolvedValue({ business: { name: 'Acme Corp' } });
    mockGetMe.mockResolvedValue({
      ...basma,
      effectiveAccess: accessDocument({ isOwner: true }),
    });
    vi.stubGlobal('PushManager', function PushManager() {});
    vi.stubGlobal('Notification', { permission: 'granted' });
    Object.defineProperty(navigator, 'serviceWorker', {
      configurable: true,
      value: {
        getRegistration: async () => ({
          pushManager: { getSubscription: async () => ({ unsubscribe }) },
        }),
      },
    });
    Object.defineProperty(window, 'location', {
      configurable: true,
      value: { hostname: 'localhost', pathname: '/', search: '', hash: '', reload },
    });

    // Amal worked here and never signed out from the Portal.
    useUserStore.setState({ user: amal });
    localStorage.setItem('rtylr:hr:active-timer:10', '{"description":"Visit to a client"}');
    localStorage.setItem('portal-theme', 'dark');
    sessionStorage.setItem('crm-sales-lead-filters:10', '{"search":"vip"}');
  });

  afterEach(() => {
    vi.unstubAllGlobals();
    Reflect.deleteProperty(navigator, 'serviceWorker');
    Object.defineProperty(window, 'location', { configurable: true, value: original });
  });

  it('clears what they left, stops their pushes and starts again as the new person', async () => {
    document.cookie = `token=${jwt(2, 10)}; path=/`;

    render(<BusinessRoute />);

    await waitFor(() => expect(reload).toHaveBeenCalledTimes(1));
    expect(unsubscribe).toHaveBeenCalledTimes(1);
    expect(localStorage.getItem('rtylr:hr:active-timer:10')).toBeNull();
    expect(localStorage.getItem('user-store')).toBeNull();
    expect(sessionStorage.length).toBe(0);
    expect(localStorage.getItem('portal-theme')).toBe('dark');
    expect(screen.queryByTestId('outlet')).toBeNull();
    expect(screen.queryByTestId('portal-shell')).toBeNull();
  });

  it('hides an open page as soon as it renders with the new session', async () => {
    document.cookie = `token=${jwt(1, 10)}; path=/`;
    mockGetMe.mockResolvedValue({
      ...amal,
      effectiveAccess: accessDocument({ isOwner: true }),
    });
    const view = render(<BusinessRoute />);
    expect(await screen.findByTestId('outlet')).toBeTruthy();

    document.cookie = `token=${jwt(2, 10)}; path=/`;
    view.rerender(<BusinessRoute />);

    await waitFor(() => expect(reload).toHaveBeenCalledTimes(1));
    expect(screen.queryByTestId('outlet')).toBeNull();
    expect(mockGetMe).toHaveBeenCalledTimes(1);
  });

  it('keeps the drafts and filters of the same person', async () => {
    document.cookie = `token=${jwt(1, 10)}; path=/`;
    mockGetMe.mockResolvedValue({
      ...amal,
      id: '1',
      effectiveAccess: accessDocument({ isOwner: true }),
    });

    render(<BusinessRoute />);

    expect(await screen.findByTestId('outlet')).toBeTruthy();
    expect(reload).not.toHaveBeenCalled();
    expect(unsubscribe).not.toHaveBeenCalled();
    expect(localStorage.getItem('rtylr:hr:active-timer:10')).not.toBeNull();
  });
});

describe('BusinessRoute on Rennili (standalone)', () => {
  const surface: StandaloneSurface = {
    portalPath: (pathname) => (pathname === '/board' ? '/pager' : '/elsewhere'),
    shell: (page) => <div data-testid="rennili-shell">{page}</div>,
  };

  beforeAll(() => initTestI18nFrom(path.resolve(import.meta.dirname, '../../locales')));

  beforeEach(() => {
    vi.clearAllMocks();
    useUserStore.setState({ user: null, token: null });
    routerState.pathname = '/board';
    mockGetConfig.mockResolvedValue({ business: { name: 'Acme Corp' } });
  });

  it('sends a signed-out visitor to sign in, coming back through the Portal path', () => {
    document.cookie = 'token=; Max-Age=0; path=/';
    const original = window.location;
    const assigned: string[] = [];
    Object.defineProperty(window, 'location', {
      configurable: true,
      value: {
        hostname: 'localhost',
        pathname: '/board',
        search: '?from=poster',
        hash: '',
        get href(): string {
          return 'http://localhost:5186/board?from=poster';
        },
        set href(value: string) {
          assigned.push(value);
        },
      },
    });
    try {
      render(<BusinessRoute standalone={surface} />);

      expect(assigned).toHaveLength(1);
      const target = new URL(assigned[0]);
      expect(target.searchParams.get('redirect')).toBe('dash');
      // The sign-in app returns to the Portal origin only; the Portal's
      // _redirects forwards /pager to Rennili's /board.
      expect(target.searchParams.get('returnTo')).toBe('/pager?from=poster');
      expect(mockGetMe).not.toHaveBeenCalled();
    } finally {
      Object.defineProperty(window, 'location', { configurable: true, value: original });
    }
  });

  it('sends a signed-out visitor where the surface says, when it names a place', () => {
    document.cookie = 'token=; Max-Age=0; path=/';
    const original = window.location;
    const assigned: string[] = [];
    const signedOutUrl = vi.fn(() => 'https://auth.example.test/register?x=1');
    Object.defineProperty(window, 'location', {
      configurable: true,
      value: {
        hostname: 'localhost',
        pathname: '/setup',
        search: '?slug=brio',
        hash: '',
        set href(value: string) {
          assigned.push(value);
        },
      },
    });
    try {
      render(<BusinessRoute standalone={{ ...surface, signedOutUrl }} />);

      expect(signedOutUrl).toHaveBeenCalledWith('/setup', '?slug=brio');
      expect(assigned).toEqual(['https://auth.example.test/register?x=1']);
      expect(mockGetMe).not.toHaveBeenCalled();
    } finally {
      Object.defineProperty(window, 'location', { configurable: true, value: original });
    }
  });

  it('lets a signed-in member open the board in the Rennili shell, not the Portal one', async () => {
    document.cookie = 'token=test-token; path=/';
    mockGetMe.mockResolvedValue({
      id: 5,
      email: 'staff@example.com',
      businessId: 10,
      effectiveAccess: accessDocument(),
    });

    render(<BusinessRoute standalone={surface} />);

    await waitFor(() => expect(screen.getByTestId('outlet')).toBeTruthy());
    expect(screen.getByTestId('rennili-shell')).toContainElement(screen.getByTestId('outlet'));
    expect(screen.queryByTestId('portal-shell')).toBeNull();
  });

  it('checks access against the Portal path the page stands for', async () => {
    document.cookie = 'token=test-token; path=/';
    routerState.pathname = '/somewhere';
    mockGetMe.mockResolvedValue({
      id: 5,
      email: 'staff@example.com',
      businessId: 10,
      effectiveAccess: accessDocument(),
    });

    render(<BusinessRoute standalone={surface} />);

    await waitFor(() =>
      expect(screen.getByRole('alert')).toHaveTextContent('You don’t have access to this page')
    );
    expect(screen.queryByTestId('outlet')).toBeNull();
  });
});
