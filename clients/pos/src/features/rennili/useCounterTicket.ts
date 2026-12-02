import { useEffect, useState } from 'react';
import { openCounterTicket } from './counterTicket';

/**
 * The Rennili URL for a counter order, or null while it loads and whenever the
 * order gets no QR. Pass no order id for orders that are not counter orders.
 */
export function useCounterTicket(orderId: string | number | null | undefined): string | null {
  const [ticket, setTicket] = useState<{ orderId: string; url: string | null } | null>(null);
  const key = orderId == null || orderId === '' ? null : String(orderId);

  useEffect(() => {
    if (!key) return;
    let live = true;
    void openCounterTicket(key).then((url) => {
      if (live) setTicket({ orderId: key, url });
    });
    return () => {
      live = false;
    };
  }, [key]);

  return key && ticket?.orderId === key ? ticket.url : null;
}
