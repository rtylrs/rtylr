import path from 'node:path';
import i18next from 'i18next';
import { render, screen, fireEvent } from '@testing-library/react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { initTestI18nFrom } from '../../../../../../test/i18nTestInstance';

vi.mock('@voxire/components', () => ({
  HelmetContainer: () => null,
}));

vi.mock('sonner', () => ({
  toast: { error: vi.fn(), success: vi.fn() },
}));

vi.mock('@voxire/auth', async (importOriginal) => {
  const actual = await importOriginal<typeof import('@voxire/auth')>();
  return {
    ...actual,
    signOut: vi.fn(),
  };
});

// Stable reference: a mock that returns a fresh object each call changes the
// `useEffect(..., [user])` dependency identity on every render and loops forever.
const STABLE_USER = vi.hoisted(() => ({ fullName: 'Jane Doe', email: 'jane@rtylr.com' }));

vi.mock('../../../../../shared/stores/userStore', () => ({
  useUserStore: () => ({ user: STABLE_USER }),
}));

type LoginEntry = {
  id: string;
  email: string;
  success: boolean;
  createdAt: string;
  method: string;
  ip: string;
  userAgent: string;
  device: { kind: 'desktop'; browser: string; platform: string };
};

const loginHistoryState = vi.hoisted(() => ({
  data: undefined as
    | { entries: LoginEntry[]; total: number; page: number; pageSize: number; hasMore: boolean }
    | undefined,
  isLoading: false,
  isError: false,
  isFetching: false,
  refetch: vi.fn(),
}));

// The guide, navigation and HR contact cards have their own tests and their own queries.
vi.mock('./EmployeeContactSettings', () => ({ default: () => null }));
vi.mock('./NavigationSettings', () => ({ default: () => null }));
vi.mock('./GuideSettings', () => ({ default: () => <div data-testid="guide-settings" /> }));
vi.mock('@tanstack/react-query', async (importOriginal) => {
  const actual = await importOriginal<typeof import('@tanstack/react-query')>();
  return {
    ...actual,
    keepPreviousData: 'keepPreviousData',
    useQuery: () => loginHistoryState,
    useMutation: () => ({ mutate: vi.fn(), mutateAsync: vi.fn(), isPending: false }),
  };
});

import Account from './Account';

const locales = path.resolve(import.meta.dirname, '../../../../../locales');

beforeEach(async () => {
  vi.clearAllMocks();
  await initTestI18nFrom(locales, 'en');
  loginHistoryState.data = { entries: [], total: 0, page: 1, pageSize: 20, hasMore: false };
  loginHistoryState.isLoading = false;
  loginHistoryState.isError = false;
  loginHistoryState.isFetching = false;
});

describe('Account: guide settings', () => {
  it('shows the guide settings, the only place to turn the guide off', () => {
    render(<Account />);

    expect(screen.getByTestId('guide-settings')).toBeInTheDocument();
  });
});

describe('Account: login history empty state', () => {
  it('shows the illustration, title and a refresh call-to-action when there is no login history', () => {
    render(<Account />);

    expect(screen.getByText('No login activity yet')).toBeInTheDocument();
    expect(screen.getByText('Sign-ins to your account will show up here.')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Refresh' })).toBeInTheDocument();
  });

  it('refetches the login history when the refresh call-to-action is clicked', () => {
    render(<Account />);

    fireEvent.click(screen.getByRole('button', { name: 'Refresh' }));

    expect(loginHistoryState.refetch).toHaveBeenCalledTimes(1);
  });

  it('shows a loading message instead of the empty state while loading', () => {
    loginHistoryState.isLoading = true;
    render(<Account />);

    expect(screen.getByText('Loading login history…')).toBeInTheDocument();
    expect(screen.queryByText('No login activity yet')).not.toBeInTheDocument();
  });

  it('does not show the empty state when there is login history', () => {
    loginHistoryState.data = {
      entries: [
        {
          id: '1',
          email: 'jane@rtylr.com',
          success: true,
          createdAt: new Date().toISOString(),
          method: 'email',
          ip: '1.2.3.4',
          userAgent: '',
          device: { kind: 'desktop', browser: 'Chrome', platform: 'macOS' },
        },
      ],
      total: 1,
      page: 1,
      pageSize: 20,
      hasMore: false,
    };
    render(<Account />);

    expect(screen.queryByText('No login activity yet')).not.toBeInTheDocument();
  });
});

const NEW_KEYS = [
  'invalidateAllSessionsDescription',
  'invalidateDialogDescription',
  'recentLoginActivity',
  'showingRange',
  'methodUnknown',
];

describe.each(['en', 'ar', 'fr'])('Account: strings in %s', (language) => {
  beforeEach(async () => {
    await initTestI18nFrom(locales, language);
  });

  it.each(NEW_KEYS)('has its own %s', (key) => {
    expect(i18next.exists(`settings.accountPage.${key}`)).toBe(true);
  });

  // One count per Arabic plural form: zero, one, two, few, many, other.
  it.each([0, 1, 2, 3, 17, 100])('counts %i sign-ins', (count) => {
    expect(i18next.exists('settings.accountPage.signInsRecorded', { count })).toBe(true);
  });
});

describe('Account: login history pager', () => {
  it('stops at the total on the last page', () => {
    loginHistoryState.data = { entries: [], total: 47, page: 3, pageSize: 20, hasMore: false };
    render(<Account />);

    expect(screen.getByText('Showing 41 to 47 of 47')).toBeInTheDocument();
  });
});
