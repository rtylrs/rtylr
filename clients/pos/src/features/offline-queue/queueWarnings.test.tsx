import { act, cleanup, render, screen, waitFor, within } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { MemoryRouter } from 'react-router-dom';
import { Toaster } from 'sonner';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { closeAllTabs, leaveRoom, shareStorageBetweenTabs } from '../../test/__tests__/browserStorage';
import { removeFakeLocks } from '../../test/fakeLocks';
import { resetServer } from '../../test/fakeTillServer';
import { switchLanguage } from '../../test/i18n';
import { clearTestBusinessToken, setTestBusinessToken } from '../../test/tokenHelper';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import { useQueueWarningStore } from '../../shared/stores/queueWarningStore';
import OfflineQueueScreen from './index';
import NotStoredBanner from './NotStoredBanner';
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
  return (
    <>
      <NotStoredBanner />
      <Toaster />
    </>
  );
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

  it('stays on the screen, with what to do', async () => {
    render(<Till />);
    leaveRoom(0);
    act(() => void enqueue({ items: [] }));
    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toContain('press Sync All');
    expect(alert.textContent).toContain('write the sale down first');
    expect(screen.queryByRole('button')).toBeNull();
  });

  it('makes the browser ask before a reload, until everything is stored', () => {
    const leaves = (): boolean => window.dispatchEvent(new Event('beforeunload', { cancelable: true }));
    render(<Till />);
    expect(leaves()).toBe(true);
    leaveRoom(0);
    let id = '';
    act(() => {
      ({ id } = enqueue({ items: [] }));
    });
    expect(leaves()).toBe(false);
    useQueueWarningStore.setState({ mayLose: true });
    expect(leaves()).toBe(true);
    useQueueWarningStore.setState({ mayLose: false });
    act(() => markSynced(id));
    expect(leaves()).toBe(true);
  });

  it('is marked in Offline Queue, and the stored ones are not', async () => {
    enqueue({ items: [], notes: 'stored' });
    leaveRoom(0);
    enqueue({ items: [], notes: 'not stored' });
    render(
      <QueryClientProvider client={new QueryClient()}>
        <MemoryRouter>
          <OfflineQueueScreen />
        </MemoryRouter>
      </QueryClientProvider>
    );
    const rows = screen.getAllByRole('listitem').filter((row) => row.textContent?.includes('Retry'));
    expect(rows.map((row) => row.textContent?.includes(NOT_STORED))).toEqual([false, true]);
    expect(within(screen.getByRole('alert')).getByText(NOT_STORED)).toBeTruthy();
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
