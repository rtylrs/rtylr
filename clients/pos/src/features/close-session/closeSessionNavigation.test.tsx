import React from 'react';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
import { clearTestBusinessToken } from '../../test/tokenHelper';
import { signInForClose } from './closeTestIdentity';
import { syncPendingSessionCloses } from './sessionCloseQueueSync';
import CloseSessionScreen from './index';

const { closeSession, navigate, toast } = vi.hoisted(() => ({
  closeSession: vi.fn(),
  navigate: vi.fn(),
  toast: { success: vi.fn(), warning: vi.fn(), error: vi.fn() },
}));

vi.mock('@voxire/api', async (original) => ({
  ...(await original<typeof import('@voxire/api')>()),
  createOneKitClient: () => ({
    closeSession,
    listSessions: async () => ({
      sessions: [{ id: '42', staffId: '1', status: 'open', locationId: '4', openingFloat: 100 }],
    }),
  }),
}));
vi.mock('react-router-dom', () => ({ useNavigate: () => navigate }));
vi.mock('sonner', () => ({ toast }));
vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));
vi.mock('../day-summary/useDaySummary', () => ({ useDaySummary: () => ({ summary: null }) }));
vi.mock('./sessionCash', () => ({ fetchSessionCash: async () => null }));

const store = useSessionCloseQueueStore;

describe('leaving a close while its POST is still in flight', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    signInForClose(42);
    store.setState({ queue: [], receipts: [] });
  });

  afterEach(() => {
    cleanup();
    clearTestBusinessToken();
  });

  it.each([true, false])('preserves the result without leaving the new page (success %s)', async (success) => {
    let answer!: () => void;
    closeSession.mockImplementation(() => new Promise((resolve, reject) => {
      answer = () => success
        ? resolve({ replayed: true })
        : reject(Object.assign(new Error('refused'), { statusCode: 422 }));
    }));
    const view = render(<CloseSessionScreen />);
    fireEvent.change(screen.getByRole('spinbutton'), { target: { value: '91' } });
    fireEvent.click(screen.getByText('Close Session'));
    await waitFor(() => expect(closeSession).toHaveBeenCalledOnce());
    const [entry] = store.getState().queue;
    expect(entry.payload.closingFloat).toBe(91);
    view.unmount();
    await act(async () => answer());
    await store.persist.rehydrate();
    if (success) {
      expect(store.getState().queue).toEqual([]);
      expect(store.getState().receipts).toMatchObject([{ id: entry.id, kind: 'replay' }]);
    } else {
      expect(store.getState().queue).toMatchObject([{ ...entry, status: 'failed' }]);
      const resend = vi.fn();
      await syncPendingSessionCloses(resend);
      expect(resend).not.toHaveBeenCalled();
    }
    expect(useRegisterSessionStore.getState().status).toBe('open');
    expect(navigate).not.toHaveBeenCalled();
    expect(toast.success).not.toHaveBeenCalled();
    expect(toast.error).not.toHaveBeenCalled();
    expect(toast.warning).not.toHaveBeenCalled();
  });
});
