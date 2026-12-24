import { useRouterState, type HistoryState } from '@tanstack/react-router';

declare module '@tanstack/react-router' {
  /** Kept with the history entry: never in the address, gone with the tab. */
  interface HistoryState {
    /** Who is about to sign in, to fill in the email. */
    signInEmail?: string;
    /** They were invited, so they have an account and need not create one. */
    invited?: boolean;
    /** The invitation on this entry was accepted, so its link is spent. */
    invitePasswordSet?: boolean;
  }
}

/** What an earlier step left on this page's history entry. */
export const useHistoryState = (): HistoryState =>
  useRouterState({ select: (s) => s.location.state });
