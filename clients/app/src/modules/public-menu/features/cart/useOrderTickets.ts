import { useCallback, useEffect, useRef, useState } from 'react';
import type { GetPublicTicketResponse } from '@voxire/voxie/pager/v1/types';
import { usePublicPagerClient } from '../../../pager/shared/lib/pagerClients';
import { createTicketPoller, type TicketPoller } from '../../../pager/shared/lib/ticketPoller';

// Shorter than the client's default so one stuck request on a weak signal
// cannot hold up the polls behind it, as on the Rennili ticket page.
const POLL_TIMEOUT_MS = 10_000;

export interface OrderTicketState {
  ticket: GetPublicTicketResponse | null;
  notFound: boolean;
  pollFailed: boolean;
}

const EMPTY: OrderTicketState = { ticket: null, notFound: false, pollFailed: false };

/**
 * Polls the Rennili ticket of every order on the page, each on its own
 * poller, every 3 seconds. A token that leaves the list stops being polled.
 */
export function useOrderTickets(tokens: string[]): {
  tickets: Record<string, OrderTicketState>;
  pollNow: (token: string) => void;
} {
  const client = usePublicPagerClient();
  const [tickets, setTickets] = useState<Record<string, OrderTicketState>>({});
  const pollers = useRef(new Map<string, TicketPoller>());
  const key = tokens.join(' ');

  useEffect(() => {
    const wanted = new Set(key ? key.split(' ') : []);
    const running = pollers.current;
    for (const [token, poller] of running) {
      if (!wanted.has(token)) {
        poller.stop();
        running.delete(token);
      }
    }
    const patch = (token: string, next: Partial<OrderTicketState>): void =>
      setTickets((all) => ({ ...all, [token]: { ...EMPTY, ...all[token], ...next } }));
    for (const token of wanted) {
      if (running.has(token)) continue;
      const poller = createTicketPoller<GetPublicTicketResponse>({
        fetchTicket: () =>
          client.getPublicTicket({ publicToken: token }, { timeoutMs: POLL_TIMEOUT_MS }),
        onTicket: (ticket) => patch(token, { ticket, pollFailed: false }),
        onNotFound: () => patch(token, { notFound: true }),
        onError: () => patch(token, { pollFailed: true }),
      });
      running.set(token, poller);
      poller.start();
    }
  }, [key, client]);

  useEffect(() => {
    const running = pollers.current;
    return () => {
      running.forEach((poller) => poller.stop());
      running.clear();
    };
  }, []);

  const pollNow = useCallback((token: string) => pollers.current.get(token)?.pollNow(), []);
  return { tickets, pollNow };
}
