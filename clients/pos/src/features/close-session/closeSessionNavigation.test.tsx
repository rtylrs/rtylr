import React from 'react';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiError } from '@voxire/voxie/pos/session/v1/client';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
import { clearTestBusinessToken } from '../../test/tokenHelper';
import { signInForClose } from './closeTestIdentity';
import { syncPendingSessionCloses } from './sessionCloseQueueSync';
import CloseSessionScreen from './index';

const { closeSession, getCurrentSession, navigate, toast } = vi.hoisted(() => ({
  getCurrentSession: vi.fn(),
  closeSession: vi.fn(),
  navigate: vi.fn(),
  toast: { success: vi.fn(), warning: vi.fn(), error: vi.fn() },
}));

vi.mock('@voxire/api', async (original) => ({
  ...(await original<typeof import('@voxire/api')>()),
  createOneKitClient: () => ({
    boundCloseSession: closeSession,
    getCurrentSession,
  }),
}));
vi.mock('react-router-dom', () => ({ useNavigate: () => navigate }));
vi.mock('sonner', () => ({ toast }));
vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));
vi.mock('../day-summary/useDaySummary', () => ({ useDaySummary: () => ({ summary: null }) }));
vi.mock('./sessionCount', () => ({
  readSessionCount: async () => ({
    kind: 'cash',
    cash: { currency: 'USD', expectedCash: 100, cashSales: 0, cashRefunds: 0, otherCurrencies: [] },
  }),
}));


const store = useSessionCloseQueueStore;

describe('verifying and submitting a close', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    signInForClose(42);
    getCurrentSession.mockResolvedValue({ hasOpenSession: true, session: { id: '42', locationId: '4' } });
    store.setState({ queue: [], receipts: [] });
  });

  afterEach(() => {
    cleanup();
    clearTestBusinessToken();
  });

  it.each(['replacement', 'missing location', 'denied', 'ambiguous', 'none'])(
    'reports no open session only for explicit absence (%s)',
    async (result) => {
      if (result === 'replacement') {
        getCurrentSession.mockResolvedValueOnce({ hasOpenSession: true, session: { id: '43', locationId: '4' } });
      } else if (result === 'missing location') {
        getCurrentSession.mockResolvedValueOnce({ hasOpenSession: true, session: { id: '42' } });
      } else if (result === 'none') {
        getCurrentSession.mockResolvedValueOnce({ hasOpenSession: false });
      } else {
        getCurrentSession.mockRejectedValueOnce(new ApiError(result === 'denied' ? 403 : 409, 'Refused'));
      }
      render(<CloseSessionScreen />);
      await screen.findByText('Expected cash in drawer');
      fireEvent.change(screen.getByRole('spinbutton'), { target: { value: '91' } });
      fireEvent.click(screen.getByText('Close Session'));
      await waitFor(() => expect(toast.error).toHaveBeenCalledWith(
        result === 'none' ? 'No open register session found.' : 'Unable to close session.'
      ));
      expect(closeSession).not.toHaveBeenCalled();
      expect(store.getState().queue).toEqual([]);
      expect(useRegisterSessionStore.getState().activeSession?.id).toBe(42);
      expect(navigate).not.toHaveBeenCalled();
    }
  );

  it.each([true, false])('preserves the result without leaving the new page (success %s)', async (success) => {
    let answer!: () => void;
    closeSession.mockImplementation(() => new Promise((resolve, reject) => {
      answer = () => success
        ? resolve({ message: 'Session closed successfully', replayed: true })
        : reject(Object.assign(new Error('refused'), { statusCode: 422 }));
    }));
    const view = render(<CloseSessionScreen />);
    await screen.findByText('Expected cash in drawer');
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
