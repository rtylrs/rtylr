import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { notifyBusinessMismatch, resetBusinessContextForTests } from '@voxire/api';
import { clearTestBusinessToken, setTestBusinessToken } from '../../test/tokenHelper';
import { sendAll } from '../../features/offline-queue/sendQueues';
import { useOfflineQueueStore } from '../stores/offlineQueueStore';
import { reportNotStored } from '../stores/queueWarningStore';
import { BusinessMismatchPrompt } from './BusinessMismatchPrompt';

const createOrder = vi.hoisted(() => vi.fn());

vi.mock('@voxire/api', async (original) => ({
  ...(await original<typeof import('@voxire/api')>()),
  createOneKitClient: () => ({ createOrder, listSessions: async () => ({}), processPayment: async () => ({}) }),
}));

describe('POS BusinessMismatchPrompt', () => {
  beforeEach(() => {
    resetBusinessContextForTests();
  });

  afterEach(() => {
    cleanup();
    resetBusinessContextForTests();
  });

  it('shows a blocking reload dialog when a business mismatch occurs', async () => {
    const onReload = vi.fn();
    render(<BusinessMismatchPrompt onReload={onReload} />);

    expect(screen.queryByRole('alertdialog')).toBeNull();

    act(() => {
      notifyBusinessMismatch({
        reason: 'server_conflict',
        expectedBusinessId: '101',
        actualBusinessId: '202',
      });
    });

    expect(await screen.findByRole('alertdialog')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: /reload pos/i }));
    expect(onReload).toHaveBeenCalledTimes(1);
  });
});

describe('another person signs in elsewhere in the browser', () => {
  const comeBack = (): void => {
    act(() => {
      document.dispatchEvent(new Event('visibilitychange'));
    });
  };

  beforeEach(() => {
    clearTestBusinessToken();
    setTestBusinessToken(101, 7);
  });

  afterEach(() => {
    cleanup();
    vi.useRealTimers();
    useOfflineQueueStore.setState({ queue: [] });
    act(() => reportNotStored('pos-offline-queue', []));
    clearTestBusinessToken();
  });

  it('asks to reload when the tab is looked at again', () => {
    const onReload = vi.fn();
    render(<BusinessMismatchPrompt onReload={onReload} />);
    setTestBusinessToken(101, 8);
    comeBack();
    expect(screen.getByRole('alertdialog').textContent).toContain('Someone else signed in');
    expect(onReload).not.toHaveBeenCalled();
  });

  it('says nothing when the same person has a new sign-in, or none for a moment', () => {
    render(<BusinessMismatchPrompt />);
    setTestBusinessToken(101, 7);
    comeBack();
    expect(screen.queryByRole('alertdialog')).toBeNull();
  });

  it('names the person, not the business, when a renewed sign-in brought somebody else', () => {
    render(<BusinessMismatchPrompt />);
    setTestBusinessToken(101, 8);
    act(() => notifyBusinessMismatch({ reason: 'token_refresh', expectedBusinessId: '101', actualBusinessId: '101' }));
    expect(screen.getByRole('alertdialog').textContent).toContain('Someone else signed in');
  });

  it('reloads after a minute when another tab never gives its turn back', async () => {
    useOfflineQueueStore.getState().enqueue({ items: [] });
    let giveBack = (_done: null): void => undefined;
    void navigator.locks.request('rtylr-pos-sending', () => new Promise<null>((resolve) => (giveBack = resolve)));
    const onReload = vi.fn();
    render(<BusinessMismatchPrompt onReload={onReload} />);
    vi.useFakeTimers();
    const sending = sendAll();
    setTestBusinessToken(101, 8);
    comeBack();
    fireEvent.click(screen.getByRole('button', { name: /reload pos/i }));
    await act(() => vi.advanceTimersByTimeAsync(50_000));
    expect(onReload).not.toHaveBeenCalled();
    await act(() => vi.advanceTimersByTimeAsync(15_000));
    expect(onReload).toHaveBeenCalledTimes(1);
    giveBack(null);
    await act(() => vi.advanceTimersByTimeAsync(1000));
    await sending;
  });

  it('says what a reload loses, and asks a second time', () => {
    const onReload = vi.fn();
    render(<BusinessMismatchPrompt onReload={onReload} />);
    setTestBusinessToken(101, 8);
    comeBack();
    expect(screen.getByRole('alertdialog').textContent).toContain('What waits on this till stays saved');
    act(() => reportNotStored('pos-offline-queue', ['oq_1']));
    expect(screen.getByRole('alertdialog').textContent).not.toContain('stays saved');
    expect(screen.getByRole('alertdialog').textContent).toContain('is not saved on this device');
    fireEvent.click(screen.getByRole('button', { name: /reload pos/i }));
    expect(onReload).not.toHaveBeenCalled();
    // The second half of a double tap is no answer.
    fireEvent.click(screen.getByRole('button', { name: 'Reload and lose it' }), { detail: 2 });
    expect(onReload).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole('button', { name: 'Reload and lose it' }));
    expect(onReload).toHaveBeenCalledTimes(1);
  });

  it('reloads only after the sale that is being sent has its answer', async () => {
    let answer = (_created: { orderId: string }): void => undefined;
    createOrder.mockImplementation(() => new Promise((resolve) => (answer = resolve)));
    useOfflineQueueStore.getState().enqueue({ items: [] });
    const onReload = vi.fn();
    render(<BusinessMismatchPrompt onReload={onReload} />);
    const sending = sendAll();
    await waitFor(() => expect(createOrder).toHaveBeenCalled());
    setTestBusinessToken(101, 8);
    comeBack();
    fireEvent.click(screen.getByRole('button', { name: /reload pos/i }));
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    expect(onReload).not.toHaveBeenCalled();

    answer({ orderId: '501' });
    await sending;
    await waitFor(() => expect(onReload).toHaveBeenCalledTimes(1));
    expect(useOfflineQueueStore.getState().queue).toEqual([]);
  });
});
