// @vitest-environment happy-dom
import React from 'react';
import { beforeEach, afterEach, describe, expect, it, vi } from 'vitest';
import { cleanup, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import {
  createMemoryHistory,
  createRootRoute,
  createRoute,
  createRouter,
  RouterProvider,
  type RouterHistory,
} from '@tanstack/react-router';
import { resetBusinessContextForTests, capturePinnedBusinessId } from '@voxire/api';
import { installCookieJar } from '../../../../../test/cookieJar';
import { initTestI18n } from '../../shared/testing/i18n';
import { useUserStore } from '../../shared/stores/userStore';
import Login from '../login/Login';
import InviteAccept from './InviteAccept';

const PORTAL = 'http://localhost:5175';
const PASSWORD = 'Correct1Horse';

function jwt(userId: number, businessId: number): string {
  const payload = btoa(JSON.stringify({ user_id: userId, business_id: businessId }))
    .replace(/\+/g, '-')
    .replace(/\//g, '_')
    .replace(/=+$/, '');
  return `eyJhbGciOiJub25lIn0.${payload}.sig${userId}`;
}

// A is the person already signed in on this browser, B the invited one.
const A = { token: jwt(1, 10), refresh: 'refresh-a', email: 'amal@example.com' };
const B = { token: jwt(2, 20), refresh: 'refresh-b', email: 'basma@example.com' };

interface Sent {
  path: string;
  authorization: string | null;
  businessId: string | null;
  body: Record<string, unknown>;
  cookies: string;
}

type Answer = () => Response | Promise<Response>;

const json = (status: number, body: unknown): Response =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json' },
  });

const VERIFY = '/hub/team/invitations/v1/invitations/verify';
const ACCEPT = '/common/auth/v1/invite/accept';
const LOGIN = '/common/auth/v1/login';
const REVOKE = '/common/auth/v1/revoke';
const ME = '/hub/user/v1/users/me';

let sent: Sent[];
let answers: Record<string, Answer>;
let visited: string[];
let replaced: string[];
let removeCookieJar: () => void;

const calls = (path: string): Sent[] => sent.filter((request) => request.path === path);

const profile = (
  person: { email: string },
  provisioning: Record<string, unknown> = {
    email_verified: true,
    mfa_required: false,
  }
): Response =>
  json(200, {
    id: '1',
    email: person.email,
    full_name: '',
    business_id: '10',
    business_name: '',
    is_console_admin: false,
    onboarded: true,
    provisioning_status: provisioning,
  });

/** Answers as whoever the request was signed in as. */
const me: Answer = () => {
  const authorization = calls(ME).slice(-1)[0]?.authorization;
  if (authorization === `Bearer ${A.token}`) return profile(A);
  if (authorization === `Bearer ${B.token}`) return profile(B);
  return json(401, { message: 'Unauthorized' });
};

function cookie(name: string): string | null {
  const match = document.cookie.match(new RegExp(`(?:^|;\\s*)${name}=([^;]+)`));
  return match ? decodeURIComponent(match[1]) : null;
}

function signInOnThisBrowser(person: { token: string; refresh: string }): void {
  document.cookie = `token=${person.token}; path=/`;
  document.cookie = `refresh_token=${person.refresh}; path=/`;
  useUserStore.setState({ isAuthenticated: true });
  capturePinnedBusinessId(person.token);
}

const realLocation = window.location;

function watchLocation(): void {
  visited = [];
  replaced = [];
  Object.defineProperty(window, 'location', {
    configurable: true,
    value: {
      protocol: 'http:',
      host: 'localhost:5176',
      hostname: 'localhost',
      origin: 'http://localhost:5176',
      pathname: '/invite/invite-code',
      search: '',
      hash: '',
      get href(): string {
        return 'http://localhost:5176/invite/invite-code';
      },
      set href(value: string) {
        visited.push(value);
      },
      assign: (value: string) => visited.push(value),
      replace: (value: string) => {
        visited.push(value);
        replaced.push(value);
      },
    },
  });
}

function open(
  history: RouterHistory = createMemoryHistory({ initialEntries: ['/invite/invite-code'] })
) {
  const root = createRootRoute();
  const router = createRouter({
    history,
    routeTree: root.addChildren([
      createRoute({ getParentRoute: () => root, path: '/', component: Login }),
      createRoute({ getParentRoute: () => root, path: '/invite/$token', component: InviteAccept }),
    ]),
  });
  const queryClient = new QueryClient({ defaultOptions: { mutations: { retry: false } } });
  render(
    <QueryClientProvider client={queryClient}>
      {/* The test router is not the app's registered one. */}
      <RouterProvider router={router as never} />
    </QueryClientProvider>
  );
  return { history, router };
}

async function setPassword(): Promise<void> {
  const user = userEvent.setup();
  await user.type(await screen.findByLabelText('Password'), PASSWORD);
  await user.type(screen.getByLabelText('Confirm password'), PASSWORD);
  await user.click(screen.getByRole('button', { name: 'Set password and join' }));
}

beforeEach(async () => {
  await initTestI18n();
  removeCookieJar = installCookieJar();
  resetBusinessContextForTests();
  useUserStore.setState({ isAuthenticated: false, loading: false, error: null, token: null });
  sent = [];
  answers = {
    [VERIFY]: () => json(200, { valid: true, email: B.email, full_name: 'Basma' }),
    [ACCEPT]: () => json(200, { message: 'ok' }),
    [LOGIN]: () => json(200, { token: B.token, refresh_token: B.refresh, email: B.email }),
    [REVOKE]: () => json(200, { revoked: true }),
    [ME]: me,
  };
  vi.stubGlobal('fetch', async (input: RequestInfo | URL, init?: RequestInit) => {
    const path = new URL(String(input)).pathname;
    const headers = new Headers(init?.headers);
    sent.push({
      path,
      authorization: headers.get('Authorization'),
      businessId: headers.get('X-Business-Id'),
      body: typeof init?.body === 'string' ? JSON.parse(init.body) : {},
      cookies: document.cookie,
    });
    const answer = answers[path];
    if (!answer) throw new Error(`unexpected request to ${path}`);
    return answer();
  });
  watchLocation();
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  Object.defineProperty(window, 'location', { configurable: true, value: realLocation });
  removeCookieJar();
});

describe('accepting an invitation where nobody is signed in', () => {
  it('signs the invited person in with the one password they typed', async () => {
    open();
    await setPassword();

    await waitFor(() => expect(visited).toEqual([PORTAL]));
    expect(calls(LOGIN).map((request) => request.body)).toEqual([
      { email: B.email, password: PASSWORD },
    ]);
    expect(cookie('token')).toBe(B.token);
    expect(cookie('refresh_token')).toBe(B.refresh);
    expect(calls(REVOKE)).toEqual([]);
    expect(screen.queryByText(/is signed in on this browser/)).toBeNull();
  });

  it('leaves no spent invitation behind the Back button', async () => {
    open();
    await setPassword();

    await waitFor(() => expect(replaced).toEqual([PORTAL]));
  });

  it('asks where this person goes, so an account that owes MFA meets the Portal gate', async () => {
    answers[ME] = () =>
      profile(B, {
        email_verified: true,
        mfa_required: true,
        mfa_enrolled: false,
        mfa_verified: false,
      });
    open();
    await setPassword();

    await waitFor(() => expect(visited).toEqual([PORTAL]));
    expect(calls(ME).map((request) => request.authorization)).toEqual([`Bearer ${B.token}`]);
  });

  it('sends an unverified email to the verification screen, as a normal sign-in does', async () => {
    answers[ME] = () => profile(B, { email_verified: false });
    open();
    await setPassword();

    await waitFor(() => expect(visited).toEqual(['/verify?email=basma%40example.com']));
  });
});

describe('accepting an invitation while someone else is signed in', () => {
  beforeEach(() => signInOnThisBrowser(A));

  it('says whose account is open and that it will be signed out', async () => {
    open();

    const notice = await screen.findByRole('status');
    expect(notice).toHaveTextContent(
      'amal@example.com is signed in on this browser. Setting your password signs that account out here.'
    );
  });

  it('replaces the other account with the invited one', async () => {
    open();
    await setPassword();

    await waitFor(() => expect(visited).toEqual([PORTAL]));
    expect(cookie('token')).toBe(B.token);
    expect(cookie('refresh_token')).toBe(B.refresh);
    expect(calls(REVOKE).map((request) => request.body)).toEqual([{ refresh_token: A.refresh }]);
    expect(calls(LOGIN)[0].authorization).toBeNull();
    // The destination is read as B, not refused for naming A's business.
    expect(calls(ME).slice(-1)[0]).toMatchObject({
      authorization: `Bearer ${B.token}`,
      businessId: '20',
    });
  });

  it('does so even when the old session cannot be revoked', async () => {
    answers[REVOKE] = () => Promise.reject(new TypeError('Failed to fetch'));
    open();
    await setPassword();

    await waitFor(() => expect(visited).toEqual([PORTAL]));
    expect(cookie('token')).toBe(B.token);
    expect(cookie('refresh_token')).toBe(B.refresh);
  });

  it('holds no session while the password is being set, in case the page is closed', async () => {
    open();
    await setPassword();

    await waitFor(() => expect(calls(ACCEPT)).toHaveLength(1));
    expect(calls(ACCEPT)[0].cookies).not.toContain(A.token);
    expect(calls(ACCEPT)[0].cookies).not.toContain(A.refresh);
  });

  it('offers sign-in as the invited person when signing in fails, with nobody signed in', async () => {
    answers[LOGIN] = () => json(500, { message: 'Authentication failed' });
    open();
    await setPassword();

    const signIn = await screen.findByRole('button', { name: 'Sign in' });
    expect(screen.getByText(/Your password has been set/)).toBeInTheDocument();
    expect(visited).toEqual([]);
    expect(cookie('token')).toBeNull();
    expect(cookie('refresh_token')).toBeNull();

    await userEvent.click(signIn);

    expect(await screen.findByLabelText('Email')).toHaveValue(B.email);
    expect(screen.getByRole('heading', { name: 'Welcome back' })).toBeInTheDocument();
    expect(visited).toEqual([]);
  });

  it('treats a sign-in answer without a session as a failed sign-in', async () => {
    answers[LOGIN] = () => json(200, { message: 'ok' });
    open();
    await setPassword();

    expect(await screen.findByRole('button', { name: 'Sign in' })).toBeInTheDocument();
    expect(visited).toEqual([]);
    expect(cookie('token')).toBeNull();
  });

  it('keeps the other account signed in when the server refuses the invitation', async () => {
    answers[ACCEPT] = () => json(400, { message: 'Invalid or expired invitation' });
    open();
    await setPassword();

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Your password is not set yet. Try again.'
    );
    expect(cookie('token')).toBe(A.token);
    expect(cookie('refresh_token')).toBe(A.refresh);
    expect(calls(REVOKE)).toEqual([]);
    expect(calls(LOGIN)).toEqual([]);
  });

  it('signs the other account out when it is unknown whether the password was set', async () => {
    answers[ACCEPT] = () => Promise.reject(new TypeError('Failed to fetch'));
    open();
    await setPassword();

    await screen.findByRole('alert');
    expect(cookie('token')).toBeNull();
    expect(cookie('refresh_token')).toBeNull();
    expect(calls(REVOKE)).toHaveLength(1);
  });

  it('shows the form without a notice when the account cannot be read', async () => {
    answers[ME] = () => json(500, { message: 'down' });
    open();

    expect(await screen.findByLabelText('Password')).toBeInTheDocument();
    await waitFor(() => expect(calls(ME)).toHaveLength(1));
    expect(screen.queryByRole('status')).toBeNull();
  });

  it('shows no notice when the invited person is the one signed in', async () => {
    answers[ME] = () => profile({ email: 'Basma@Example.com' });
    open();

    expect(await screen.findByLabelText('Password')).toBeInTheDocument();
    await waitFor(() => expect(calls(ME)).toHaveLength(1));
    expect(screen.queryByRole('status')).toBeNull();
  });

  it('says it in Arabic', async () => {
    await initTestI18n('ar');
    open();

    const notice = await screen.findByRole('status');
    expect(notice).toHaveTextContent(A.email);
    expect(notice).not.toHaveTextContent(/signed in/);
    expect(notice).toHaveTextContent(/[؀-ۿ]/);
  });
});

describe('an invitation whose password is already set', () => {
  it('stays on success when the page is loaded again and the link is spent', async () => {
    answers[LOGIN] = () => json(500, { message: 'Authentication failed' });
    const { history } = open();
    await setPassword();
    await screen.findByRole('button', { name: 'Sign in' });

    // A refresh, or Back from another page, mounts the screen afresh.
    cleanup();
    answers[VERIFY] = () => json(200, { valid: false });
    open(history);

    expect(await screen.findByText(/Your password has been set/)).toBeInTheDocument();
    expect(screen.queryByText('Invalid invitation')).toBeNull();
    // On the first load and just before the password was sent, never after it.
    expect(calls(VERIFY)).toHaveLength(2);
  });

  it('still refuses a link that was never valid', async () => {
    answers[VERIFY] = () => json(200, { valid: false });
    open();

    expect(await screen.findByRole('heading', { name: 'Invalid invitation' })).toBeInTheDocument();
  });
});
