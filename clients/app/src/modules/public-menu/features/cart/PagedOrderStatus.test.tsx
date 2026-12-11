import React from 'react';
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

// The order page as the route renders it, for a venue that pages its orders:
// the Rennili ticket is polled and rung through the real alarm, with only the
// network, the browser's audio and the push plumbing faked.

vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));

const navigateSpy = vi.hoisted(() => vi.fn());
const searchState = vi.hoisted(() => ({ value: '' }));
vi.mock('@tanstack/react-router', () => ({
  useParams: () => ({ id: '101' }),
  useRouterState: () => searchState.value,
  useNavigate: () => navigateSpy,
}));

const orderApi = vi.hoisted(() => ({ getPublicOrderStatus: vi.fn() }));
vi.mock('../../shared/lib/clients', () => ({ orderClient: orderApi }));

const pagerApi = vi.hoisted(() => ({ getPublicTicket: vi.fn(), acknowledgeTicket: vi.fn() }));
vi.mock('../../../pager/shared/lib/clients', () => ({ publicPagerClient: pagerApi }));

const push = vi.hoisted(() => ({
  key: '',
  perm: 'unsupported' as NotificationPermission | 'unsupported',
  ask: vi.fn(),
  askNow: vi.fn(),
  follow: vi.fn(),
  showLocal: vi.fn(),
  closeLocal: vi.fn(),
}));
vi.mock('../../../pager/shared/lib/pushAlerts', async (importOriginal) => {
  const actual = await importOriginal<typeof PushAlerts>();
  return {
    ...actual,
    usePushKey: () => push.key,
    notificationPermission: () => push.perm,
    askPushPermission: push.ask,
    askPushPermissionNow: push.askNow,
    followTicketByPush: push.follow,
    showTicketNotification: push.showLocal,
    closeTicketNotification: push.closeLocal,
  };
});

vi.mock('../../../../shared/alarm/readyAlarm', async () => {
  const { createAlarm } = await import('../../../../shared/alarm/alarm');
  const { createFakeAlarmEnvironment } =
    await import('../../../../shared/alarm/testing/fakeAlarmEnvironment');
  const fakeAlarm = createFakeAlarmEnvironment();
  return { readyAlarm: createAlarm({ bellSrc: 'bell.wav', env: fakeAlarm.env }), fakeAlarm };
});

import OrderStatus from './OrderStatus';
import { readyAlarm } from '../../../../shared/alarm/readyAlarm';
import { BELL_WATCHDOG_MS, RING_GAP_MS } from '../../../../shared/alarm/alarm';
import type * as PushAlerts from '../../../pager/shared/lib/pushAlerts';
import { TICKET_POLL_INTERVAL_MS } from '../../../pager/shared/lib/ticketPoller';
import { readActiveOrders, saveActiveOrder } from '../../shared/stores/activeOrderStore';
import { initTestI18n } from '../../shared/testing/i18n';

const SEARCH = '?number=ORD-20261202-0042&business_id=7&public_token=pt-a&pager_token=tok-a';
const NOW = '2026-12-02T10:00:00.000Z';

const pending = {
  label: '42',
  labelKind: 'number',
  status: 'waiting',
  orderStatus: 'pending',
  source: 'menu',
  venueName: 'Acme Cafe',
  venueLogoUrl: 'https://cdn.example.test/acme.png',
  serverTime: NOW,
};
const accepted = {
  ...pending,
  orderStatus: 'confirmed',
  alertAt: NOW,
  expectedReadyAt: '2026-12-02T10:17:00.000Z',
};
const cancelled = {
  ...pending,
  status: 'cancelled',
  orderStatus: 'cancelled',
  cancelReason: 'Kitchen closed early',
  alertAt: NOW,
};

let tickets: Record<string, unknown> = {};

const nextPoll = (): Promise<void> =>
  act(async () => {
    await vi.advanceTimersByTimeAsync(TICKET_POLL_INTERVAL_MS);
  });

// Long enough for one bell to end: a step that rings once is quiet after it.
const oneRingOver = (): Promise<void> =>
  act(async () => {
    await vi.advanceTimersByTimeAsync(BELL_WATCHDOG_MS + RING_GAP_MS);
  });

beforeEach(async () => {
  await initTestI18n('en');
  window.localStorage.clear();
  vi.useFakeTimers({ shouldAdvanceTime: true });
  searchState.value = SEARCH;
  tickets = { 'tok-a': pending };
  orderApi.getPublicOrderStatus.mockReset().mockResolvedValue({ status: 'pending' });
  pagerApi.getPublicTicket
    .mockReset()
    .mockImplementation(({ publicToken }: { publicToken: string }) =>
      Promise.resolve(tickets[publicToken])
    );
  pagerApi.acknowledgeTicket.mockReset().mockResolvedValue({});
  push.key = '';
  push.perm = 'unsupported';
  push.ask.mockReset();
  push.askNow.mockReset().mockReturnValue(null);
  push.follow.mockReset().mockResolvedValue(true);
  push.showLocal.mockReset().mockResolvedValue(true);
  push.closeLocal.mockReset().mockResolvedValue(undefined);
});

afterEach(() => {
  vi.useRealTimers();
});

describe('menu order page with a Rennili ticket', () => {
  it('follows the ticket every few seconds under the venue brand, not the order status', async () => {
    const { container } = render(<OrderStatus />);

    expect(await screen.findByRole('heading', { name: 'Order 42' })).toBeInTheDocument();
    expect(screen.getByText('Waiting for Acme Cafe to accept your order')).toBeInTheDocument();
    expect(screen.getByText('Acme Cafe')).toBeInTheDocument();
    expect(container.querySelector('header img')).toHaveAttribute(
      'src',
      'https://cdn.example.test/acme.png'
    );
    expect(screen.getByText('by Rennili')).toBeInTheDocument();
    expect(readyAlarm.getSnapshot().ringing).toBe(false);

    await nextPoll();
    expect(pagerApi.getPublicTicket).toHaveBeenCalledTimes(2);
    expect(pagerApi.getPublicTicket).toHaveBeenCalledWith(
      { publicToken: 'tok-a' },
      expect.objectContaining({ timeoutMs: expect.any(Number) })
    );
    expect(orderApi.getPublicOrderStatus).not.toHaveBeenCalled();
    // The order is kept with its ticket, so the menu's banner links back here.
    expect(readActiveOrders()[0]).toMatchObject({ orderId: '101', pagerToken: 'tok-a' });
  });

  it('rings once when the venue accepts, shows the estimate, and asks for nothing', async () => {
    tickets = { 'tok-a': accepted };
    render(<OrderStatus />);

    expect(await screen.findByText('Acme Cafe accepted your order')).toBeInTheDocument();
    expect(screen.getByText('Ready in 15–20 min')).toBeInTheDocument();
    const steps = screen.getByRole('list', { name: 'Order progress' });
    expect(within(steps).getByText('Accepted').closest('li')).toHaveAttribute(
      'aria-current',
      'step'
    );
    await waitFor(() => expect(readyAlarm.getSnapshot().ringing).toBe(true));
    // The lock-screen copy goes through the menu's own worker and opens this page.
    await waitFor(() =>
      expect(push.showLocal).toHaveBeenCalledWith(
        expect.objectContaining({
          token: 'tok-a',
          title: 'Order 42 accepted',
          channel: expect.objectContaining({ swUrl: '/menu-order-sw.js' }),
          url: expect.stringContaining('pager_token=tok-a'),
          persistent: false,
        })
      )
    );
    expect(screen.queryByRole('button', { name: 'Got it' })).not.toBeInTheDocument();
    await oneRingOver();
    expect(readyAlarm.getSnapshot().ringing).toBe(false);
    expect(pagerApi.acknowledgeTicket).not.toHaveBeenCalled();

    // The kitchen starting on it is a new step: it rings once more.
    tickets = {
      'tok-a': { ...accepted, orderStatus: 'preparing', alertAt: '2026-12-02T10:02:00.000Z' },
    };
    await nextPoll();
    expect(await screen.findByText("We're preparing your order")).toBeInTheDocument();
    expect(readyAlarm.getSnapshot().ringing).toBe(true);
    await oneRingOver();
    expect(readyAlarm.getSnapshot().ringing).toBe(false);

    // Ready rings until the customer answers.
    tickets = {
      'tok-a': { ...accepted, status: 'ready', orderStatus: 'ready', readyAt: NOW },
    };
    await nextPoll();
    expect(await screen.findByRole('button', { name: 'I have it' })).toBeInTheDocument();
    await oneRingOver();
    await oneRingOver();
    expect(readyAlarm.getSnapshot().ringing).toBe(true);
    await act(async () => {
      fireEvent.click(screen.getByRole('button', { name: 'I have it' }));
    });
    expect(pagerApi.acknowledgeTicket).toHaveBeenCalledWith({ publicToken: 'tok-a' });
    expect(readyAlarm.getSnapshot().ringing).toBe(false);
  });

  it('says why the order was cancelled and rings once', async () => {
    tickets = { 'tok-a': cancelled };
    render(<OrderStatus />);

    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent('Order cancelled');
    expect(alert).toHaveTextContent('Reason: Kitchen closed early');
    await waitFor(() => expect(readyAlarm.getSnapshot().ringing).toBe(true));
    await oneRingOver();

    expect(readyAlarm.getSnapshot().ringing).toBe(false);
    expect(screen.queryByRole('button', { name: 'Got it' })).not.toBeInTheDocument();
    expect(pagerApi.acknowledgeTicket).not.toHaveBeenCalled();
    // A cancelled order leaves the menu's banner but stays on this page.
    expect(readActiveOrders()).toEqual([]);
    expect(screen.getByRole('alert')).toHaveTextContent('Reason: Kitchen closed early');
  });

  it("lists the customer's other orders at the venue, each ringing on its own", async () => {
    saveActiveOrder({
      orderId: '102',
      orderNumber: 'ORD-20261202-0043',
      businessId: '7',
      publicToken: 'pt-b',
      pagerToken: 'tok-b',
      status: 'confirmed',
      createdAt: Date.now(),
    });
    saveActiveOrder({
      orderId: '201',
      orderNumber: 'ORD-OTHER',
      businessId: '8',
      publicToken: 'pt-c',
      pagerToken: 'tok-c',
      status: 'pending',
      createdAt: Date.now(),
    });
    tickets = {
      'tok-a': accepted,
      'tok-b': { ...pending, label: '43', status: 'ready', orderStatus: 'ready', readyAt: NOW },
    };
    render(<OrderStatus />);

    expect(
      await screen.findByRole('heading', { name: 'Your other orders at Acme Cafe' })
    ).toBeInTheDocument();
    const other = screen.getByRole('region', { name: 'Order 43' });
    expect(within(other).getByText('Your order is ready!')).toBeInTheDocument();
    expect(screen.queryByRole('region', { name: /ORD-OTHER/ })).not.toBeInTheDocument();
    expect(pagerApi.getPublicTicket).not.toHaveBeenCalledWith(
      { publicToken: 'tok-c' },
      expect.anything()
    );
    await waitFor(() => expect(readyAlarm.getSnapshot().ringing).toBe(true));

    // Order 42 was only accepted: no answer asked. Order 43 is ready, so the
    // phone keeps ringing for it until it is answered.
    const main = screen.getByRole('region', { name: 'Order 42' });
    expect(within(main).queryByRole('button', { name: 'Got it' })).not.toBeInTheDocument();
    await oneRingOver();
    await oneRingOver();
    expect(readyAlarm.getSnapshot().ringing).toBe(true);

    fireEvent.click(within(other).getByRole('button', { name: 'I have it' }));
    await waitFor(() =>
      expect(pagerApi.acknowledgeTicket).toHaveBeenCalledWith({ publicToken: 'tok-b' })
    );
    await waitFor(() => expect(readyAlarm.getSnapshot().ringing).toBe(false));
  });

  it('turns on sound and lock-screen alerts for every open order in one tap', async () => {
    push.key = 'server-key';
    push.perm = 'default';
    push.askNow.mockReturnValue(Promise.resolve('granted' as NotificationPermission));
    tickets = { 'tok-a': accepted };
    render(<OrderStatus />);

    fireEvent.click(await screen.findByRole('button', { name: 'Turn on alerts' }));

    expect(readyAlarm.getSnapshot().unlocked).toBe(true);
    expect(push.ask).toHaveBeenCalledWith('server-key');
    await waitFor(() =>
      expect(push.follow).toHaveBeenLastCalledWith({
        publicKey: 'server-key',
        token: 'tok-a',
        channel: expect.objectContaining({
          swUrl: '/menu-order-sw.js',
          scope: '/menu/order-status/',
        }),
        text: expect.objectContaining({
          confirmed: { title: 'Order 42 accepted', body: 'Acme Cafe accepted your order.' },
          url: expect.stringContaining('/menu/order-status/101?'),
        }),
      })
    );
    await waitFor(() =>
      expect(screen.queryByRole('button', { name: 'Turn on alerts' })).not.toBeInTheDocument()
    );
  });

  it('finds the ticket in the order list when the link came back without it', async () => {
    saveActiveOrder({
      orderId: '101',
      orderNumber: 'ORD-20261202-0042',
      businessId: '7',
      publicToken: 'pt-a',
      pagerToken: 'tok-a',
      status: 'pending',
      createdAt: Date.now(),
    });
    searchState.value = '?business_id=7&public_token=pt-a';
    render(<OrderStatus />);

    expect(
      await screen.findByText('Waiting for Acme Cafe to accept your order')
    ).toBeInTheDocument();
    expect(orderApi.getPublicOrderStatus).not.toHaveBeenCalled();
  });

  it('keeps the plain 15 second order status without a ticket', async () => {
    searchState.value = '?business_id=7&public_token=pt-a';
    render(<OrderStatus />);

    await waitFor(() => expect(orderApi.getPublicOrderStatus).toHaveBeenCalledTimes(1));
    expect(pagerApi.getPublicTicket).not.toHaveBeenCalled();
    expect(screen.queryByText('by Rennili')).not.toBeInTheDocument();
  });

  it('renders the steps in Arabic', async () => {
    await initTestI18n('ar');
    tickets = { 'tok-a': accepted };
    render(<OrderStatus />);

    expect(await screen.findByText('قبل Acme Cafe طلبك')).toBeInTheDocument();
    expect(screen.getByText('جاهز خلال 15–20 دقيقة')).toBeInTheDocument();
    expect(screen.getByText('من رنّيلي')).toBeInTheDocument();
  });
});
