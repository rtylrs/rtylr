import type { CloseScope } from '../../features/close-session/closeIdentity';
import { create } from 'zustand';

export type RegisterSessionStatus = 'unknown' | 'open' | 'none';

export interface ActiveRegisterSession {
  id: number;
  scope?: CloseScope;
  openingFloat: number | null;
  openedAt?: string;
}

interface RegisterSessionState {
  status: RegisterSessionStatus;
  submittingOrigin?: string;
  cashRevision: number;
  /** The other location where this account's drawer is still open, while that blocks this till. */
  openElsewhere: number | null;
  activeSession: ActiveRegisterSession | null;
  setStatus: (status: RegisterSessionStatus) => void;
  setActiveSession: (session: ActiveRegisterSession | null) => void;
}

// Not persisted: the server owns register sessions, so the status is read
// again after every sign-in instead of trusted from a previous shift.
export const useRegisterSessionStore = create<RegisterSessionState>()((set) => ({
  status: 'unknown',
  cashRevision: 0,
  openElsewhere: null,
  activeSession: null,
  setStatus: (status) =>
    set((state) => ({
      status,
      openElsewhere: null,
      activeSession: status === 'none' ? null : state.activeSession,
    })),
  setActiveSession: (activeSession) =>
    set({
      activeSession,
      openElsewhere: null,
      status: activeSession ? 'open' : 'none',
    }),
}));
