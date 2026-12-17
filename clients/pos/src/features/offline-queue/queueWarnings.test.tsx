import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { Toaster } from 'sonner';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { closeAllTabs, leaveRoom, shareStorageBetweenTabs } from '../../test/__tests__/browserStorage';
import { removeFakeLocks } from '../../test/fakeLocks';
import { resetServer } from '../../test/fakeTillServer';
import { switchLanguage } from '../../test/i18n';
import { clearTestBusinessToken, setTestBusinessToken } from '../../test/tokenHelper';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import { sendWaiting } from './sendQueues';
import { useQueueWarnings } from './useQueueWarnings';

vi.mock('@voxire/api', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/api')>()),
  createOneKitClient: (await import('../../test/fakeTillServer')).fakeTillClient,
}));

const MINUTE = 60_000;
const NOT_STORED = 'Not saved on this device';
const OTHER_TAB = 'Another till tab has been sending for a long time';

const Till = (): React.JSX.Element => {
  useQueueWarnings();
  return <Toaster />;
};

const { enqueue, markSynced } = useOfflineQueueStore.getState();

beforeEach(() => {
  resetServer();
  clearTestBusinessToken();
  setTestBusinessToken(101);
  useOfflineQueueStore.setState({ queue: [] });
  shareStorageBetweenTabs();
});

afterEach(async () => {
  cleanup();
  vi.useRealTimers();
  closeAllTabs();
  vi.restoreAllMocks();
  useOfflineQueueStore.setState({ queue: [] });
  clearTestBusinessToken();
  await switchLanguage('en');
});

describe('a sale the browser did not store', () => {
  it('is told to the cashier until it is stored or sent', async () => {
    render(<Till />);
    const first = enqueue({ items: [], notes: 'x'.repeat(3000) });
    leaveRoom(0);
    act(() => void enqueue({ items: [], notes: 'y'.repeat(4500) }));
    expect(await screen.findByText(NOT_STORED)).toBeTruthy();
    act(() => markSynced(first.id));
    await waitFor(() => expect(screen.queryByText(NOT_STORED)).toBeNull());
  });

  it('comes back after OK when one more is not stored', async () => {
    render(<Till />);
    leaveRoom(0);
    act(() => void enqueue({ items: [] }));
    await screen.findByText(NOT_STORED);
    fireEvent.click(screen.getByRole('button', { name: 'OK' }));
    await waitFor(() => expect(screen.queryByText(NOT_STORED)).toBeNull());
    act(() => void enqueue({ items: [] }));
    expect(await screen.findByText(NOT_STORED)).toBeTruthy();
  });

  it.each([
    ['ar', 'لم يُحفظ على هذا الجهاز'],
    ['fr', 'Non enregistré sur cet appareil'],
  ] as const)('is written in %s too', async (language, title) => {
    await switchLanguage(language);
    render(<Till />);
    leaveRoom(0);
    act(() => void enqueue({ items: [] }));
    expect(await screen.findByText(title)).toBeTruthy();
  });

  it('says nothing when everything is stored', async () => {
    render(<Till />);
    act(() => void enqueue({ items: [] }));
    await expect(screen.findByText(NOT_STORED, {}, { timeout: 200 })).rejects.toThrow();
  });
});

describe('a turn to send that another tab does not give back', () => {
  let giveBack = (): void => undefined;

  it.each([
    ['with the browser lock', (): void => void navigator.locks.request('rtylr-pos-sending', () => new Promise((free) => (giveBack = () => free(null))))],
    [
      'in a browser without it',
      (): void => {
        removeFakeLocks();
        const hold = (): void =>
          window.localStorage.setItem('pos-sending:101', JSON.stringify({ tab: 'other', until: Date.now() + 3 * MINUTE }));
        hold();
        const holding = setInterval(hold, 15_000);
        giveBack = () => {
          clearInterval(holding);
          window.localStorage.removeItem('pos-sending:101');
        };
      },
    ],
  ])('is told after 3 minutes, %s', async (_name, take) => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    render(<Till />);
    take();
    enqueue({ items: [] });
    const sending = sendWaiting();
    await act(() => vi.advanceTimersByTimeAsync(2 * MINUTE));
    expect(screen.queryByText(OTHER_TAB)).toBeNull();
    await act(() => vi.advanceTimersByTimeAsync(MINUTE + 5000));
    expect(await screen.findByText(OTHER_TAB)).toBeTruthy();
    giveBack();
    await act(() => vi.advanceTimersByTimeAsync(5000));
    await sending;
    await waitFor(() => expect(screen.queryByText(OTHER_TAB)).toBeNull());
  });
});
