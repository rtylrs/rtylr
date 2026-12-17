import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import {
  createMemoryHistory,
  createRootRoute,
  createRoute,
  createRouter,
  RouterProvider,
} from '@tanstack/react-router';
import { createInstance } from 'i18next';
import { I18nextProvider, initReactI18next } from 'react-i18next';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { resetBusinessContextForTests } from '@voxire/api';
import { installCookieJar } from '../../../../../test/cookieJar';
import auth from '../../locales/en/auth.json';
import InviteAccept from './InviteAccept';

// What the page does with each answer, or none, while someone else is signed in
// on this browser. The server is stubbed at `fetch`.

const VERIFY = '/hub/team/invitations/v1/invitations/verify';
const ACCEPT = '/common/auth/v1/invite/accept';
const LOGIN = '/common/auth/v1/login';
const REVOKE = '/common/auth/v1/revoke';

const amalToken = `e30.${btoa(JSON.stringify({ user_id: 1, business_id: 10 })).replace(/=+$/, '')}.sig`;

type Answer = () => Promise<Response>;
const json = (body: unknown, status = 200): Promise<Response> =>
  Promise.resolve(
    new Response(JSON.stringify(body), {
      status,
      headers: { 'Content-Type': 'application/json' },
    })
  );
const noConnection: Answer = () => Promise.reject(new TypeError('Failed to fetch'));
const validInvitation: Answer = () => json({ valid: true, email: 'basma@example.com' });

describe('the answers to an invitation', () => {
  let removeCookieJar: () => void;
  let sent: string[];
  let answers: Record<string, Answer>;

  beforeEach(() => {
    removeCookieJar = installCookieJar();
    document.cookie = `token=${amalToken}; path=/`;
    document.cookie = 'refresh_token=refresh-a; path=/';
    resetBusinessContextForTests();
    sent = [];
    answers = {
      [VERIFY]: validInvitation,
      [ACCEPT]: () => json({ message: 'ok' }),
      [REVOKE]: () => json({ revoked: true }),
      '/hub/user/v1/users/me': () => json({ id: '1', email: 'amal@example.com' }),
    };
    vi.spyOn(globalThis, 'fetch').mockImplementation((input) => {
      const { pathname } = new URL(input instanceof Request ? input.url : String(input));
      sent.push(pathname);
      return (answers[pathname] ?? (() => json({ message: 'Not found' }, 404)))();
    });
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
    resetBusinessContextForTests();
    removeCookieJar();
  });

  const openForm = async (): Promise<void> => {
    const i18n = createInstance();
    await i18n.use(initReactI18next).init({
      lng: 'en',
      resources: { en: { translation: { auth } } },
      interpolation: { escapeValue: false },
    });
    const root = createRootRoute();
    const router = createRouter({
      routeTree: root.addChildren([
        createRoute({ getParentRoute: () => root, path: '/', component: () => null }),
        createRoute({
          getParentRoute: () => root,
          path: '/invite/$token',
          component: InviteAccept,
        }),
      ]),
      history: createMemoryHistory({ initialEntries: ['/invite/made-up-code'] }),
    });
    render(
      <I18nextProvider i18n={i18n}>
        <QueryClientProvider client={new QueryClient()}>
          <RouterProvider router={router as never} />
        </QueryClientProvider>
      </I18nextProvider>
    );
    await screen.findByLabelText('Confirm password');
  };

  const setPassword = (): void => {
    for (const label of ['Password', 'Confirm password']) {
      fireEvent.change(screen.getByLabelText(label), { target: { value: 'Made-up-Pass-1' } });
    }
    fireEvent.click(screen.getByRole('button', { name: 'Set password and join' }));
  };

  const expectAmalUntouched = (): void => {
    expect(document.cookie).toContain(`token=${amalToken}`);
    expect(document.cookie).toContain('refresh_token=refresh-a');
    expect(sent).not.toContain(ACCEPT);
    expect(sent).not.toContain(REVOKE);
  };

  it.each<[string, Answer]>([
    ['there is no connection', noConnection],
    ['the check fails', () => json({ message: 'Bad gateway' }, 502)],
  ])('leaves the signed-in account alone when %s', async (_, answer) => {
    await openForm();
    for (const path of Object.keys(answers)) answers[path] = noConnection;
    answers[VERIFY] = answer;
    setPassword();

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'We could not reach rtylr, so your password is not set yet. Check your connection and try again.'
    );
    expectAmalUntouched();

    // The same form works once the server answers.
    answers[VERIFY] = validInvitation;
    answers[ACCEPT] = () => json({ message: 'Invalid or expired invitation' }, 400);
    fireEvent.click(screen.getByRole('button', { name: 'Set password and join' }));
    await waitFor(() => expect(sent).toContain(ACCEPT));
  });

  it('leaves the signed-in account alone while the check is under way', async () => {
    await openForm();
    const checks = sent.filter((path) => path === VERIFY).length;
    answers[VERIFY] = () => new Promise(() => undefined);
    setPassword();

    await waitFor(() => expect(sent.filter((path) => path === VERIFY)).toHaveLength(checks + 1));
    expectAmalUntouched();
  });

  it('leaves the signed-in account alone when the link was used in the meantime', async () => {
    await openForm();
    answers[VERIFY] = () => json({ valid: false });
    setPassword();

    expect(await screen.findByText('Invalid invitation')).toBeInTheDocument();
    expectAmalUntouched();
  });

  it.each([401, 429])('says the password is set when the sign-in answers %i', async (status) => {
    answers[LOGIN] = () => json({ message: 'Please try again shortly' }, status);
    await openForm();
    setPassword();

    expect(await screen.findByRole('heading', { name: "You're all set!" })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Sign in' })).toBeInTheDocument();
    expect(screen.queryByRole('alert')).toBeNull();
    expect(sent.filter((path) => path === LOGIN)).toHaveLength(1);
    expect(document.cookie).not.toContain('token=');
  });
});
