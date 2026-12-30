import path from 'node:path';
import i18next from 'i18next';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { initTestI18nFrom } from '../../../test/i18nTestInstance';

vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));
vi.mock('react-qrcode-logo', () => ({ QRCode: () => null }));
vi.mock('sonner', () => ({ toast: { error: vi.fn(), success: vi.fn() } }));

const server = vi.hoisted(() => ({ getSecurityState: vi.fn(), verifyMFA: vi.fn() }));
vi.mock('../../shared/lib/clients', () => ({ securityClient: server }));

const account = vi.hoisted(() => ({ user: null as unknown, setUser: vi.fn() }));
vi.mock('../../shared/stores/userStore', () => ({
  useUserStore: (selector: (state: typeof account) => unknown) => selector(account),
}));

import Security from './Security';

const locales = path.resolve(import.meta.dirname, '../../locales');
const PHONE =
  'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) Version/18.0 Mobile Safari/604.1';
const LAPTOP = 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/126.0.0.0 Safari/537.36';
const devices = [
  {
    id: '9',
    ip: '192.0.2.7',
    userAgent: LAPTOP,
    createdAt: '2026-12-20T09:30:00Z',
    isCurrent: true,
  },
  // The server leaves an empty address and a false out of its answer.
  { id: '8', userAgent: PHONE, createdAt: '2026-12-28T18:00:00Z' },
  { id: '7' },
];

function show(state: Record<string, unknown>) {
  server.getSecurityState.mockResolvedValue({ state });
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={client}>
      <Security />
    </QueryClientProvider>
  );
}

describe('signed in devices', () => {
  beforeEach(async () => {
    vi.clearAllMocks();
    account.user = null;
    server.verifyMFA.mockResolvedValue({});
    await initTestI18nFrom(locales, 'en');
  });

  it('names each device, when it signed in, and marks this one', async () => {
    show({ mfaVerified: true, activeSessions: devices });
    const [laptop, phone, unknown] = await screen.findAllByRole('listitem');

    expect(within(laptop!).getByText('Chrome on Windows')).toBeInTheDocument();
    expect(within(laptop!).getByText('This device')).toBeInTheDocument();
    expect(within(laptop!).getByText('192.0.2.7')).toBeInTheDocument();
    expect(within(laptop!).getByText(/^Signed in .*Dec.*2026/)).toBeInTheDocument();
    expect(within(phone!).getByText('Safari on iPhone')).toBeInTheDocument();
    expect(within(phone!).queryByText('This device')).not.toBeInTheDocument();
    expect(unknown).toHaveTextContent(/^Unknown device$/);
  });

  it('asks for the code first, then shows the devices', async () => {
    const withCode = { mfaRequired: true, mfaEnrolled: true };
    // The browser still remembers an earlier code that the server no longer accepts.
    account.user = { provisioningStatus: { mfaVerified: true } };
    show({ ...withCode, mfaVerified: false });
    expect(await screen.findByText('Enter your code to see this.')).toBeInTheDocument();

    server.getSecurityState.mockResolvedValue({
      state: { ...withCode, mfaVerified: true, activeSessions: devices },
    });
    fireEvent.change(screen.getByLabelText('Authenticator code'), { target: { value: '123456' } });
    fireEvent.click(screen.getByRole('button', { name: 'Verify code' }));

    await waitFor(() => expect(screen.getAllByRole('listitem')).toHaveLength(3));
    expect(screen.queryByText('Enter your code to see this.')).not.toBeInTheDocument();
    expect(screen.queryByLabelText('Authenticator code')).not.toBeInTheDocument();
  });

  it('names the missing setup when a code is required and none is set up', async () => {
    show({ mfaRequired: true, mfaVerified: false });
    expect(await screen.findByText('Enrollment required')).toBeInTheDocument();
    expect(screen.queryByText('No sign-ins to show.')).not.toBeInTheDocument();
  });

  it('says so when there is nothing to show', async () => {
    show({ mfaVerified: true });
    expect(await screen.findByText('No sign-ins to show.')).toBeInTheDocument();
  });

  it.each([{}, { mfaRequired: true, mfaEnrolled: true }])(
    'says nothing about the list when the server does not send it yet, with %o',
    async (state) => {
      show(state);
      expect(await screen.findByText('Signed in devices')).toBeInTheDocument();
      expect(screen.queryByText('No sign-ins to show.')).not.toBeInTheDocument();
      expect(screen.queryByText('Enter your code to see this.')).not.toBeInTheDocument();
      expect(screen.queryByText('Enrollment required')).not.toBeInTheDocument();
    }
  );

  it.each(['en', 'ar', 'fr'])('has its own texts in %s', async (language) => {
    await initTestI18nFrom(locales, language);
    for (const key of ['title', 'description', 'thisDevice', 'signedIn', 'enterCode', 'none']) {
      expect(i18next.exists(`common.signedInDevices.${key}`), key).toBe(true);
    }
  });
});
