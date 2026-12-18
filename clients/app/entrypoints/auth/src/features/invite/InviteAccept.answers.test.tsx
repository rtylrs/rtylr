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
import Login from '../login/Login';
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
const validInvitation: Answer = () =>
  json({ valid: true, email: 'basma@example.com', business_name: 'Salt & <b>Pepper</b>' });
const acceptedInvitation: Answer = () => json({ accepted: true });

describe('the answers to an invitation', () => {
  let removeCookieJar: () => void;
  let sent: string[];
  let answers: Record<string, Answer>;
  let history: ReturnType<typeof createMemoryHistory>;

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

  const openPage = async (): Promise<void> => {
    const i18n = createInstance();
    await i18n.use(initReactI18next).init({
      lng: 'en',
      resources: { en: { translation: { auth } } },
      interpolation: { escapeValue: false },
    });
    history = createMemoryHistory({ initialEntries: ['/invite/made-up-code'] });
    const root = createRootRoute();
    const router = createRouter({
      routeTree: root.addChildren([
        createRoute({ getParentRoute: () => root, path: '/', component: Login }),
        createRoute({
          getParentRoute: () => root,
          path: '/invite/$token',
          component: InviteAccept,
        }),
      ]),
      history,
    });
    render(
      <I18nextProvider i18n={i18n}>
        <QueryClientProvider client={new QueryClient()}>
          <RouterProvider router={router as never} />
        </QueryClientProvider>
      </I18nextProvider>
    );
  };

  const openForm = async (): Promise<void> => {
    await openPage();
    await screen.findByLabelText('Confirm password');
  };

  const nobodySignedIn = (): void => {
    document.cookie = 'token=; Max-Age=0; path=/';
    document.cookie = 'refresh_token=; Max-Age=0; path=/';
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

  it('offers both ways in when the invitation was accepted in the meantime', async () => {
    await openForm();
    answers[VERIFY] = acceptedInvitation;
    setPassword();

    expect(
      await screen.findByRole('button', { name: 'Continue as amal@example.com' })
    ).toBeEnabled();
    expect(screen.getByRole('button', { name: 'Sign in with another account' })).toBeEnabled();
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

  it('names the business that invites, and the person it invites', async () => {
    await openForm();

    expect(screen.getByText(/invited you to join/)).toHaveTextContent(
      'Salt & <b>Pepper</b> invited you to join their team on rtylr as basma@example.com.'
    );
  });

  it('says who is invited when the server does not name the business', async () => {
    answers[VERIFY] = () => json({ valid: true, email: 'basma@example.com' });
    await openForm();

    expect(screen.getByText(/^You have been invited to join a team on rtylr as/)).toHaveTextContent(
      'basma@example.com'
    );
  });

  describe('a link that was used before', () => {
    beforeEach(() => {
      answers[VERIFY] = acceptedInvitation;
    });

    it('says so and offers to sign in, without naming the account', async () => {
      nobodySignedIn();
      await openPage();

      await screen.findByRole('heading', { name: 'This invitation was already accepted' });
      expect(screen.queryByText('Invalid invitation')).toBeNull();
      fireEvent.click(await screen.findByRole('button', { name: 'Sign in' }));

      expect(await screen.findByLabelText('Email')).toHaveValue('');
      expect(screen.queryByRole('button', { name: 'Create one' })).toBeNull();
    });
  });

  describe.each<[string, Answer]>([
    ['was used before', acceptedInvitation],
    ['is not valid', () => json({ valid: false })],
  ])('a link that %s', (_, answer) => {
    const WHO = '/hub/user/v1/users/me';
    beforeEach(() => {
      answers[VERIFY] = answer;
    });

    it('asks whoever is signed in here which account to open', async () => {
      await openPage();

      await screen.findByRole('button', { name: 'Continue as amal@example.com' });
      expect(screen.getByRole('status')).toHaveTextContent('signs amal@example.com out here');
      expectAmalUntouched();

      fireEvent.click(screen.getByRole('button', { name: 'Sign in with another account' }));
      expect(await screen.findByLabelText('Email')).toHaveValue('');
      expect(document.cookie).not.toContain('token=');
    });

    it.each<[string, Answer]>([
      ['there is no connection', noConnection],
      ['the server fails', () => json({ message: 'Bad gateway' }, 502)],
    ])('warns before it signs out an account it cannot name: %s', async (_case, who) => {
      answers[WHO] = who;
      await openPage();

      const signIn = await screen.findByRole('button', { name: 'Sign in with another account' });
      await waitFor(() => expect(signIn).toBeEnabled());
      expect(screen.getByRole('status')).toHaveTextContent(
        'Another account is signed in on this browser. Signing in here signs it out.'
      );
      expectAmalUntouched();
    });

    it('does not warn when nobody is signed in any more', async () => {
      nobodySignedIn();
      await openPage();

      await waitFor(() =>
        expect(screen.getByRole('button', { name: /^(Sign in|Go to sign in)$/ })).toBeEnabled()
      );
      expect(screen.queryByRole('status')).toBeNull();
    });
  });

  it.each<[string, Answer]>([
    ['there is no connection', noConnection],
    ['the server fails', () => json({ message: 'Could not check the invitation' }, 500)],
  ])('does not call the link invalid when %s', async (_, answer) => {
    answers[VERIFY] = answer;
    await openPage();

    await screen.findByRole('heading', { name: 'We could not check your invitation' });
    expect(screen.queryByText('Invalid invitation')).toBeNull();

    answers[VERIFY] = validInvitation;
    fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
    expect(await screen.findByLabelText('Confirm password')).toBeInTheDocument();
  });

  describe('an answer that got lost', () => {
    it('says the invitation was accepted when the password was set', async () => {
      await openForm();
      answers[ACCEPT] = () => {
        answers[VERIFY] = acceptedInvitation;
        return noConnection();
      };
      setPassword();

      await screen.findByRole('heading', { name: 'This invitation was already accepted' });
      fireEvent.click(screen.getByRole('button', { name: 'Sign in' }));
      expect(await screen.findByLabelText('Email')).toHaveValue('basma@example.com');
      expect(screen.queryByRole('button', { name: 'Create one' })).toBeNull();
      expect(history.location.href).not.toContain('basma');
    });

    it('says the password is not known to be set, and a retry finds out', async () => {
      await openForm();
      answers[ACCEPT] = () => {
        answers[VERIFY] = noConnection;
        return noConnection();
      };
      setPassword();

      expect(await screen.findByRole('alert')).toHaveTextContent(
        'The connection was lost, so we do not know yet whether your password is set. Try again to find out.'
      );

      // Still no connection: that does not mean that the password is not set.
      const checks = sent.filter((path) => path === VERIFY).length;
      fireEvent.click(screen.getByRole('button', { name: 'Set password and join' }));
      await waitFor(() => expect(sent.filter((path) => path === VERIFY)).toHaveLength(checks + 1));
      expect(await screen.findByRole('alert')).toHaveTextContent('we do not know yet');

      answers[VERIFY] = acceptedInvitation;
      fireEvent.click(screen.getByRole('button', { name: 'Set password and join' }));
      await screen.findByRole('heading', { name: 'This invitation was already accepted' });
      expect(sent.filter((path) => path === ACCEPT)).toHaveLength(1);
    });

    it('says the password is not set while the invitation is still open', async () => {
      await openForm();
      answers[ACCEPT] = () => json({ message: 'Bad gateway' }, 502);
      setPassword();

      expect(await screen.findByRole('alert')).toHaveTextContent(
        'Your password is not set yet. Try again.'
      );
    });
  });

  it.each<[string, Answer, number, string]>([
    ['a refusal', validInvitation, 400, 'Your password is not set yet. Try again.'],
    ['too many tries', validInvitation, 429, 'Too many tries. Wait a minute, then try again.'],
  ])('explains %s in the language of the page', async (_, check, status, text) => {
    answers[VERIFY] = check;
    answers[ACCEPT] = () => json({ message: 'Invalid or expired invitation' }, status);
    await openForm();
    setPassword();

    expect(await screen.findByRole('alert')).toHaveTextContent(text);
    expect(document.cookie).toContain(`token=${amalToken}`);
  });

  it('knows that a refused password is not set, even when the check after it fails', async () => {
    await openForm();
    answers[ACCEPT] = () => {
      answers[VERIFY] = noConnection;
      return json({ message: 'Invalid or expired invitation' }, 400);
    };
    setPassword();

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Your password is not set yet. Try again.'
    );
  });

  it('keeps the email of the invited person for the sign-in page', async () => {
    answers[LOGIN] = () => json({ message: 'Please try again shortly' }, 429);
    await openForm();
    setPassword();
    fireEvent.click(await screen.findByRole('button', { name: 'Sign in' }));

    expect(await screen.findByLabelText('Email')).toHaveValue('basma@example.com');
    expect(screen.queryByRole('button', { name: 'Create one' })).toBeNull();
    expect(history.location.href).toBe('/');
  });
});
