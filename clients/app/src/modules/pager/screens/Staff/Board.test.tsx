import React from 'react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));
vi.mock('@tanstack/react-router', () => ({
  Link: ({ to, children, ...props }: { to: string; children: React.ReactNode }) => (
    <a href={to} {...props}>
      {children}
    </a>
  ),
}));

const qrValues = vi.hoisted(() => [] as string[]);
vi.mock('react-qrcode-logo', () => ({
  QRCode: ({ value }: { value: string }) => {
    qrValues.push(value);
    return <canvas data-testid="qr" />;
  },
}));

const api = vi.hoisted(() => ({
  listTickets: vi.fn(),
  labelTicket: vi.fn(),
  markReady: vi.fn(),
  remindTicket: vi.fn(),
  undoReady: vi.fn(),
  collectTicket: vi.fn(),
  setOrderStatus: vi.fn(),
  setTicketEta: vi.fn(),
  setBusyMode: vi.fn(),
  getSettings: vi.fn(),
  updateSettings: vi.fn(),
}));
vi.mock('../../shared/lib/clients', () => ({ staffPagerClient: api }));

const getConfig = vi.hoisted(() => vi.fn());
vi.mock('../../../../shared/lib/clients', () => ({ configClient: { getConfig } }));

import Board from './Board';
import { createEffectiveAccess } from '../../../../../test/effectiveAccess';
import { useUserStore } from '../../../../shared/stores/userStore';
import { RENNILI_URL } from '@voxire/config';
import { TICKET_POLL_INTERVAL_MS } from '../../shared/lib/ticketPoller';
import { initTestI18n } from '../../shared/testing/i18n';

const newPhone = {
  id: '5',
  code: '427',
  status: 'waiting',
  createdAt: '2026-11-19T10:03:00.000Z',
};
const tickets = [
  { id: '1', label: '41', labelKind: 'number', status: 'waiting' },
  { id: '2', label: 'Sara', labelKind: 'name', status: 'waiting' },
  {
    id: '3',
    label: '40',
    labelKind: 'number',
    status: 'ready',
    acknowledgedAt: '2026-11-19T10:05:20.000Z',
  },
  newPhone,
];
const serverTime = '2026-11-19T10:06:00.000Z';

function renderBoard() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <Board />
    </QueryClientProvider>
  );
}

const section = async (name: RegExp): Promise<HTMLElement> => {
  const heading = await screen.findByRole('heading', { name });
  return heading.closest('section') as HTMLElement;
};

beforeAll(async () => {
  await initTestI18n('en');
});

beforeEach(() => {
  qrValues.length = 0;
  Object.values(api).forEach((mock) => mock.mockReset().mockResolvedValue({}));
  api.listTickets.mockResolvedValue({ tickets, serverTime });
  api.getSettings.mockResolvedValue({ enabled: true, labelMode: 'either' });
  getConfig.mockReset().mockResolvedValue({ business: { slug: 'acme' } });
  useUserStore.setState({
    user: {
      businessSlug: 'acme',
      effectiveAccess: createEffectiveAccess(undefined, { isOwner: true }),
    },
  });
});

afterEach(() => {
  vi.useRealTimers();
});

describe('pager staff board', () => {
  it('sorts open tickets into new phones, waiting and ready', async () => {
    renderBoard();

    const fresh = await section(/^New phones\s*1$/);
    const waiting = await section(/^Waiting\s*2$/);
    const ready = await section(/^Ready\s*1$/);

    expect(within(fresh).getAllByText('427').length).toBeGreaterThan(0);
    expect(within(fresh).getByText('3m')).toBeInTheDocument();
    expect(within(waiting).getByText('41')).toBeInTheDocument();
    expect(within(waiting).getByText('Sara')).toBeInTheDocument();
    expect(within(ready).getByText('40')).toBeInTheDocument();
    expect(within(ready).getByText('Customer is on the way')).toBeInTheDocument();
  });

  it('shows how each phone is followed and flags a ready order nobody answers', async () => {
    api.listTickets.mockResolvedValue({
      serverTime,
      tickets: [
        {
          id: '1',
          label: '41',
          labelKind: 'number',
          status: 'waiting',
          phoneSeenAt: '2026-11-19T10:05:50.000Z',
        },
        { id: '2', label: 'Sara', labelKind: 'name', status: 'waiting', pushOn: true },
        {
          id: '3',
          label: '40',
          labelKind: 'number',
          status: 'ready',
          readyAt: '2026-11-19T10:04:30.000Z',
        },
      ],
    });
    renderBoard();

    const waiting = await section(/^Waiting\s*2$/);
    const ready = await section(/^Ready\s*1$/);
    expect(within(waiting).getByText('Page open')).toBeInTheDocument();
    expect(within(waiting).getByText('Lock-screen alerts on')).toBeInTheDocument();
    expect(within(ready).getByText('Phone not reachable')).toBeInTheDocument();
    expect(within(ready).getByText('Not answering. Call out 40')).toBeInTheDocument();
  });

  it('does not flag a ready order that was answered or rang a moment ago', async () => {
    api.listTickets.mockResolvedValue({
      serverTime,
      tickets: [
        {
          id: '3',
          label: '40',
          labelKind: 'number',
          status: 'ready',
          readyAt: '2026-11-19T10:05:30.000Z',
        },
        {
          id: '4',
          label: '39',
          labelKind: 'number',
          status: 'ready',
          readyAt: '2026-11-19T10:00:00.000Z',
          acknowledgedAt: '2026-11-19T10:00:10.000Z',
        },
      ],
    });
    renderBoard();

    await section(/^Ready\s*2$/);
    expect(screen.queryByText(/Not answering/)).not.toBeInTheDocument();
  });

  it('shows a phone that scans within one poll', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    api.listTickets.mockResolvedValueOnce({ tickets: [], serverTime });
    api.listTickets.mockResolvedValue({ tickets: [newPhone], serverTime });
    renderBoard();
    await section(/^New phones\s*0$/);

    await act(async () => {
      await vi.advanceTimersByTimeAsync(TICKET_POLL_INTERVAL_MS);
    });

    const fresh = await section(/^New phones\s*1$/);
    expect(within(fresh).getAllByText('427').length).toBeGreaterThan(0);
  });

  // The cashier types an order number on a card that shows a code number, so
  // the two must never read alike.
  it('captions the code apart from the order number it is labelled with', async () => {
    renderBoard();
    const fresh = await section(/^New phones\s*1$/);
    const codeBadge = within(fresh).getByText('Code');
    expect(codeBadge.nextElementSibling).toHaveTextContent('427');
    expect(codeBadge.nextElementSibling).toHaveAttribute('dir', 'ltr');
    const input = within(fresh).getByLabelText('Order number or name for code 427');
    expect(input).toHaveAttribute('placeholder', 'Order number or name');

    // Once labelled, the order number is the card's text, captioned Order.
    const waiting = await section(/^Waiting\s*2$/);
    expect(within(waiting).getByText('41').previousElementSibling).toHaveTextContent('Order');
    expect(within(waiting).queryByText('427')).not.toBeInTheDocument();
  });

  it('still shows the code of a phone that scanned before the numbers', async () => {
    api.listTickets.mockResolvedValue({
      tickets: [{ ...newPhone, code: 'PANDA2' }],
      serverTime,
    });
    renderBoard();
    const fresh = await section(/^New phones\s*1$/);
    expect(within(fresh).getAllByText('PANDA2').length).toBeGreaterThan(0);
    expect(within(fresh).getByLabelText('Order number or name for code PANDA2')).toBeEnabled();
  });

  it('labels a new phone with what the cashier types', async () => {
    renderBoard();
    const input = await screen.findByLabelText('Order number or name for code 427');
    expect(input).toHaveAttribute('inputmode', 'text');

    fireEvent.change(input, { target: { value: ' Sara ' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    await waitFor(() => expect(api.labelTicket).toHaveBeenCalledWith({ id: '5', label: 'Sara' }));
    await waitFor(() => expect(input).toHaveValue(''));
    await waitFor(() => expect(api.listTickets).toHaveBeenCalledTimes(2));
  });

  it('opens a numeric keyboard and shapes the entry as a receipt number in number mode', async () => {
    api.getSettings.mockResolvedValue({ enabled: true, labelMode: 'number' });
    renderBoard();
    const input = await screen.findByLabelText('Order number for code 427');
    await waitFor(() => expect(input).toHaveAttribute('inputmode', 'numeric'));

    fireEvent.change(input, { target: { value: '٤٢' } });

    expect(input).toHaveValue('42');
  });

  it('says so when another open order has the number', async () => {
    api.labelTicket.mockRejectedValue({ statusCode: 409, code: 'label_taken' });
    renderBoard();
    const input = await screen.findByLabelText('Order number or name for code 427');

    fireEvent.change(input, { target: { value: '41' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    expect(
      await screen.findByText('Another open order already has this number.')
    ).toBeInTheDocument();
    expect(input).toHaveValue('41');
  });

  it.each([
    ['Ready: 41', 'markReady', '1'],
    ['Remove: 41', 'collectTicket', '1'],
    ['Remove phone 427', 'collectTicket', '5'],
    ['Call again: 40', 'remindTicket', '3'],
    ['Undo: 40', 'undoReady', '3'],
    ['Collected: 40', 'collectTicket', '3'],
  ] as const)('"%s" calls %s and reloads the board', async (name, method, id) => {
    renderBoard();

    fireEvent.click(await screen.findByRole('button', { name }));

    await waitFor(() => expect(api[method]).toHaveBeenCalledWith({ id }));
    await waitFor(() => expect(api.listTickets).toHaveBeenCalledTimes(2));
  });

  it('changes what orders are labelled by', async () => {
    api.updateSettings.mockResolvedValue({ enabled: true, labelMode: 'name' });
    renderBoard();

    fireEvent.click(await screen.findByRole('button', { name: 'Settings' }));
    const mode = await screen.findByRole('combobox', { name: 'Label orders by' });
    await waitFor(() => expect(mode).toBeEnabled());
    expect(mode).toHaveTextContent('Order number or name');
    expect(screen.queryByText('Only numbers entered here')).not.toBeInTheDocument();

    fireEvent.click(mode);
    fireEvent.click(screen.getByRole('option', { name: 'Customer name' }));

    await waitFor(() => expect(api.updateSettings).toHaveBeenCalledWith({ labelMode: 'name' }));
    await waitFor(() => expect(mode).toHaveTextContent('Customer name'));
  });

  it('shows the settings to a member without pos:pager:manage, without letting them change any', async () => {
    useUserStore.setState({
      user: {
        businessSlug: 'acme',
        effectiveAccess: createEffectiveAccess('pos', { permissions: ['pos:orders:create'] }),
      },
    });
    renderBoard();

    fireEvent.click(await screen.findByRole('button', { name: 'Settings' }));
    const enabled = await screen.findByRole('switch', { name: 'Pager on' });
    await waitFor(() => expect(enabled).toBeChecked());
    expect(enabled).toBeDisabled();
    expect(screen.getByLabelText('Label orders by')).toBeDisabled();
    expect(screen.getByLabelText('Usual time to prepare an order')).toBeDisabled();
    expect(screen.getByLabelText('Ringtone')).toBeDisabled();
    expect(
      screen.getByRole('switch', { name: 'Customers type their receipt number' })
    ).toBeDisabled();
    expect(screen.getByLabelText('Google review link')).toBeDisabled();
    expect(
      screen.getByText(
        'Only owners, admins, POS Admins, or roles with the pos:pager:manage permission can change these settings.'
      )
    ).toBeInTheDocument();
    // Running the board is still theirs to do.
    expect(await screen.findByRole('button', { name: 'Ready: 41' })).toBeEnabled();
    expect(screen.getByLabelText('Order number or name for code 427')).toBeEnabled();
  });

  it('lets a member with pos:pager:manage change settings without being an owner or admin', async () => {
    api.updateSettings.mockResolvedValue({ enabled: false, labelMode: 'either' });
    useUserStore.setState({
      user: {
        businessSlug: 'acme',
        effectiveAccess: createEffectiveAccess('pos', { permissions: ['pos:pager:manage'] }),
      },
    });
    renderBoard();

    fireEvent.click(await screen.findByRole('button', { name: 'Settings' }));
    const enabled = await screen.findByRole('switch', { name: 'Pager on' });
    await waitFor(() => expect(enabled).toBeChecked());
    expect(enabled).toBeEnabled();
    expect(screen.getByLabelText('Label orders by')).toBeEnabled();

    fireEvent.click(enabled);
    await waitFor(() => expect(api.updateSettings).toHaveBeenCalledWith({ enabled: false }));
  });

  it('warns while the pager is switched off', async () => {
    // A false flag is absent from the decoded answer, not false.
    api.getSettings.mockResolvedValue({});
    renderBoard();

    expect(
      await screen.findByText("The pager is off. Customers can't scan until you switch it on.")
    ).toBeInTheDocument();
  });

  it('shows the venue QR and the link it opens', async () => {
    renderBoard();

    fireEvent.click(await screen.findByRole('button', { name: 'Counter QR' }));
    const link = await screen.findByRole('link', { name: /\/acme$/ });
    expect(link).toHaveAttribute('href', `${RENNILI_URL}/acme`);
    expect(qrValues).toContain(`${RENNILI_URL}/acme`);
  });

  it('links to the counter display and the poster', async () => {
    renderBoard();

    expect(await screen.findByRole('link', { name: 'Counter display' })).toHaveAttribute(
      'href',
      '/display'
    );
    expect(screen.getByRole('link', { name: 'Print the counter poster' })).toHaveAttribute(
      'href',
      '/poster'
    );
  });

  it.each([
    ['invalid_transition', 'This order has already moved on.'],
    [undefined, "That didn't work. Try again."],
  ])('explains a refused change (%s)', async (code, message) => {
    api.markReady.mockRejectedValue({ statusCode: 409, code });
    renderBoard();

    fireEvent.click(await screen.findByRole('button', { name: 'Ready: 41' }));

    expect(await screen.findByText(message)).toBeInTheDocument();
  });

  it('tells a member without permission instead of showing an empty board', async () => {
    api.listTickets.mockRejectedValue({ statusCode: 403 });
    renderBoard();

    expect(await screen.findByText("You don't have access to the pager.")).toBeInTheDocument();
    expect(screen.queryByRole('heading', { name: /New phones/ })).not.toBeInTheDocument();
  });

  describe('ready-time estimates', () => {
    it('presets the venue time on a new phone and lets the cashier pick another', async () => {
      api.getSettings.mockResolvedValue({ enabled: true, labelMode: 'either', prepMinutes: 8 });
      renderBoard();

      const newPhones = await section(/^New phones/);
      const times = await within(newPhones).findByRole('group', { name: 'Ready in' });
      expect(within(times).getByRole('button', { name: '8 min' })).toHaveAttribute(
        'aria-pressed',
        'true'
      );
      fireEvent.click(within(times).getByRole('button', { name: '15 min' }));
      fireEvent.change(within(newPhones).getByLabelText(/for code 427/), {
        target: { value: '43' },
      });
      fireEvent.click(within(newPhones).getByRole('button', { name: 'Save' }));

      await waitFor(() =>
        expect(api.labelTicket).toHaveBeenCalledWith({ id: '5', label: '43', prepMinutes: 15 })
      );
    });

    it('follows the venue time when it loads after the phone appears', async () => {
      let loadSettings: (value: object) => void = () => undefined;
      api.getSettings.mockReturnValue(
        new Promise((resolve) => {
          loadSettings = resolve;
        })
      );
      renderBoard();
      const newPhones = await section(/^New phones/);
      await within(newPhones).findByLabelText(/for code 427/);

      loadSettings({ enabled: true, labelMode: 'either', prepMinutes: 10 });
      const times = await within(newPhones).findByRole('group', { name: 'Ready in' });
      expect(within(times).getByRole('button', { name: '10 min' })).toHaveAttribute(
        'aria-pressed',
        'true'
      );
    });

    it('shows no time picker when the venue gives no estimate', async () => {
      renderBoard();
      const newPhones = await section(/^New phones/);
      await within(newPhones).findByLabelText(/for code 427/);
      expect(within(newPhones).queryByRole('group', { name: 'Ready in' })).not.toBeInTheDocument();
    });

    it('shows how long is left on a waiting order', async () => {
      api.listTickets.mockResolvedValue({
        tickets: [
          {
            id: '1',
            label: '41',
            labelKind: 'number',
            status: 'waiting',
            expectedReadyAt: '2026-11-19T10:09:00.000Z',
          },
        ],
        serverTime,
      });
      renderBoard();

      expect(await screen.findByText('Due in 3 min')).toBeInTheDocument();
    });
  });

  it('saves the venue review link and turns on typed receipt numbers', async () => {
    api.updateSettings.mockImplementation(async (patch: object) => ({
      enabled: true,
      labelMode: 'either',
      ...patch,
    }));
    renderBoard();
    fireEvent.click(await screen.findByRole('button', { name: 'Settings' }));

    const link = await screen.findByLabelText('Google review link');
    await waitFor(() => expect(link).toBeEnabled());
    fireEvent.change(link, { target: { value: 'https://g.page/r/acme/review' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save link' }));
    await waitFor(() =>
      expect(api.updateSettings).toHaveBeenCalledWith({
        reviewUrl: 'https://g.page/r/acme/review',
      })
    );

    const numbers = screen.getByRole('switch', { name: 'Customers type their receipt number' });
    await waitFor(() => expect(numbers).toBeEnabled());
    fireEvent.click(numbers);
    await waitFor(() => expect(api.updateSettings).toHaveBeenCalledWith({ customerNumbers: true }));
  });

  describe('menu and counter orders', () => {
    const orders = [
      { id: '1', label: '41', labelKind: 'number', status: 'waiting' },
      {
        id: '11',
        label: '53',
        labelKind: 'number',
        status: 'waiting',
        orderId: '9053',
        orderStatus: 'confirmed',
        source: 'counter',
      },
      {
        id: '12',
        label: '54',
        labelKind: 'number',
        status: 'waiting',
        orderId: '9054',
        orderStatus: 'preparing',
        source: 'menu',
        expectedReadyAt: '2026-11-19T10:16:00.000Z',
      },
      {
        id: '10',
        label: '52',
        labelKind: 'number',
        status: 'waiting',
        orderId: '9052',
        orderStatus: 'pending',
        source: 'menu',
      },
      {
        id: '13',
        label: '55',
        labelKind: 'number',
        status: 'ready',
        orderId: '9055',
        orderStatus: 'ready',
        source: 'menu',
      },
    ];

    beforeEach(() => {
      api.listTickets.mockResolvedValue({ tickets: orders, serverTime, canManageOrders: true });
    });

    it('labels each order with its step and source, and puts the one to accept first', async () => {
      renderBoard();

      const waiting = await section(/^Waiting\s*4$/);
      const tiles = within(waiting).getAllByRole('listitem');
      expect(tiles[0]).toHaveTextContent('52');
      expect(within(tiles[0]).getByText('New order')).toBeInTheDocument();
      expect(within(tiles[0]).getByText('Menu')).toBeInTheDocument();
      const counter = tiles.find((tile) => within(tile).queryByText('53'));
      expect(within(counter as HTMLElement).getByText('Accepted')).toBeInTheDocument();
      expect(within(counter as HTMLElement).getByText('Counter')).toBeInTheDocument();
      expect(within(waiting).getByText('Preparing')).toBeInTheDocument();
      // A walk-in phone keeps its plain card.
      const walkIn = tiles.find((tile) => within(tile).queryByText('41')) as HTMLElement;
      expect(within(walkIn).queryByText(/^(Menu|Counter)$/)).not.toBeInTheDocument();
      expect(screen.getByRole('button', { name: '1 new order to accept' })).toBeInTheDocument();
    });

    it.each([
      ['Accept: 52', '10', 'confirmed'],
      ['Start preparing: 53', '11', 'preparing'],
      ['Ready: 54', '12', 'ready'],
      ['Collected: 55', '13', 'served'],
      ['Undo: 55', '13', 'preparing'],
    ] as const)('"%s" moves the POS order to %s', async (name, id, status) => {
      renderBoard();

      fireEvent.click(await screen.findByRole('button', { name }));

      await waitFor(() => expect(api.setOrderStatus).toHaveBeenCalledWith({ id, status }));
      await waitFor(() => expect(api.listTickets).toHaveBeenCalledTimes(2));
      expect(api.markReady).not.toHaveBeenCalled();
      expect(api.collectTicket).not.toHaveBeenCalled();
    });

    it('calls a ready order again', async () => {
      renderBoard();
      fireEvent.click(await screen.findByRole('button', { name: 'Call again: 55' }));
      await waitFor(() => expect(api.remindTicket).toHaveBeenCalledWith({ id: '13' }));
    });

    it('rejects a new order with the reason the customer is shown', async () => {
      renderBoard();

      fireEvent.click(await screen.findByRole('button', { name: 'Reject: 52' }));
      const reason = screen.getByLabelText('Reason shown to the customer');
      expect(reason).toHaveFocus();
      fireEvent.change(reason, { target: { value: '  Sold out ' } });
      fireEvent.click(screen.getByRole('button', { name: 'Reject order: 52' }));

      await waitFor(() =>
        expect(api.setOrderStatus).toHaveBeenCalledWith({
          id: '10',
          status: 'cancelled',
          reason: 'Sold out',
        })
      );
    });

    it('cancels an accepted order without a reason, or keeps it', async () => {
      renderBoard();

      fireEvent.click(await screen.findByRole('button', { name: 'Cancel: 53' }));
      fireEvent.click(screen.getByRole('button', { name: 'Keep order' }));
      expect(screen.queryByLabelText('Reason shown to the customer')).not.toBeInTheDocument();

      fireEvent.click(screen.getByRole('button', { name: 'Cancel: 53' }));
      fireEvent.click(screen.getByRole('button', { name: 'Cancel order: 53' }));
      await waitFor(() =>
        expect(api.setOrderStatus).toHaveBeenCalledWith({ id: '11', status: 'cancelled' })
      );
      expect(api.setOrderStatus.mock.calls[0]?.[0]).not.toHaveProperty('reason', '');
    });

    it('says that a paid order has to be refunded before it can be cancelled', async () => {
      api.setOrderStatus.mockRejectedValue({ statusCode: 409, code: 'order_status_refused' });
      renderBoard();

      fireEvent.click(await screen.findByRole('button', { name: 'Cancel: 53' }));
      fireEvent.click(screen.getByRole('button', { name: 'Cancel order: 53' }));

      expect(
        await screen.findByText(
          "This order is already paid, so it can't be cancelled. Refund it at the till first."
        )
      ).toBeInTheDocument();
    });

    it('shows orders read-only to staff who cannot manage orders', async () => {
      api.listTickets.mockResolvedValue({ tickets: orders, serverTime, canManageOrders: false });
      renderBoard();

      const waiting = await section(/^Waiting\s*4$/);
      expect(within(waiting).getByText('New order')).toBeInTheDocument();
      expect(
        within(waiting).getAllByText('Only staff who can manage orders can change this order.')
      ).toHaveLength(3);
      for (const name of ['Accept: 52', 'Reject: 52', 'Ready: 54', 'Collected: 55']) {
        expect(screen.queryByRole('button', { name })).not.toBeInTheDocument();
      }
      expect(
        screen.queryByRole('button', { name: 'Change ready time: 54' })
      ).not.toBeInTheDocument();
      expect(screen.queryByRole('button', { name: 'Call again: 55' })).not.toBeInTheDocument();
      // Walk-in phones are still theirs to run.
      expect(screen.getByRole('button', { name: 'Ready: 41' })).toBeEnabled();
      expect(screen.getByRole('button', { name: 'Change ready time: 41' })).toBeEnabled();
    });

    it('explains an order change the POS refused or the member may not make', async () => {
      api.setOrderStatus.mockRejectedValueOnce({ statusCode: 409, code: 'order_status_refused' });
      api.setOrderStatus.mockRejectedValueOnce({ statusCode: 403 });
      renderBoard();

      fireEvent.click(await screen.findByRole('button', { name: 'Accept: 52' }));
      expect(
        await screen.findByText("The POS didn't accept this change. Check the order in the POS.")
      ).toBeInTheDocument();

      fireEvent.click(screen.getByRole('button', { name: 'Accept: 52' }));
      expect(
        await screen.findByText('Only staff who can manage orders can change orders.')
      ).toBeInTheDocument();
    });

    it('gives a preparing order a new ready time', async () => {
      renderBoard();

      fireEvent.click(await screen.findByRole('button', { name: 'Change ready time: 54' }));
      const times = screen.getByRole('group', { name: 'New ready time for 54' });
      fireEvent.click(within(times).getByRole('button', { name: '5 min sooner' }));
      await waitFor(() => expect(api.setTicketEta).toHaveBeenCalledWith({ id: '12', minutes: 5 }));
      // A pending order is estimated again once accepted, so it has no time button.
      expect(
        screen.queryByRole('button', { name: 'Change ready time: 52' })
      ).not.toBeInTheDocument();
    });
  });

  describe('ready time', () => {
    beforeEach(() => {
      api.listTickets.mockResolvedValue({
        serverTime,
        tickets: [
          {
            id: '1',
            label: '41',
            labelKind: 'number',
            status: 'waiting',
            expectedReadyAt: '2026-11-19T10:09:00.000Z',
          },
          { id: '2', label: 'Sara', labelKind: 'name', status: 'waiting' },
        ],
      });
    });

    it.each([
      ['5 min later', 8],
      ['15 min later', 18],
      ['5 min sooner', 1],
    ])('"%s" on a walk-in order due in 3 min asks for %s min', async (name, minutes) => {
      renderBoard();

      fireEvent.click(await screen.findByRole('button', { name: 'Change ready time: 41' }));
      fireEvent.click(screen.getByRole('button', { name }));

      await waitFor(() => expect(api.setTicketEta).toHaveBeenCalledWith({ id: '1', minutes }));
      await waitFor(() =>
        expect(screen.queryByRole('group', { name: /New ready time/ })).not.toBeInTheDocument()
      );
    });

    it('takes a typed time, and cannot move up an order with no estimate', async () => {
      renderBoard();

      fireEvent.click(await screen.findByRole('button', { name: 'Change ready time: Sara' }));
      const times = screen.getByRole('group', { name: 'New ready time for Sara' });
      expect(within(times).getByRole('button', { name: '5 min sooner' })).toBeDisabled();
      const set = within(times).getByRole('button', { name: 'Set' });
      const typed = within(times).getByLabelText('Minutes from now');
      fireEvent.change(typed, { target: { value: '121' } });
      expect(set).toBeDisabled();
      fireEvent.change(typed, { target: { value: '25' } });
      fireEvent.click(set);

      await waitFor(() => expect(api.setTicketEta).toHaveBeenCalledWith({ id: '2', minutes: 25 }));
    });
  });

  describe('Busy Mode', () => {
    it('shows how long it has left and turns it off', async () => {
      api.listTickets.mockResolvedValue({
        tickets,
        serverTime,
        busyExtraMinutes: 15,
        busyUntil: '2026-11-19T10:28:30.000Z',
      });
      api.setBusyMode.mockResolvedValue({ busyExtraMinutes: 0, busyUntil: '' });
      renderBoard();

      expect(await screen.findByText('Busy Mode: new orders get +15 min')).toBeInTheDocument();
      expect(screen.getByText('23 min left')).toBeInTheDocument();
      fireEvent.click(screen.getByRole('button', { name: 'Turn off' }));

      await waitFor(() =>
        expect(api.setBusyMode).toHaveBeenCalledWith({ extraMinutes: 0, forMinutes: undefined })
      );
      await waitFor(() => expect(api.listTickets).toHaveBeenCalledTimes(2));
      expect(api.updateSettings).not.toHaveBeenCalled();
    });

    it('turns on with the extra minutes and how long it lasts', async () => {
      api.setBusyMode.mockResolvedValue({ busyExtraMinutes: 20, busyUntil: '' });
      renderBoard();

      fireEvent.click(await screen.findByRole('button', { name: 'Busy mode' }));
      const extra = screen.getByRole('group', { name: 'Add to new orders' });
      fireEvent.click(within(extra).getByRole('button', { name: '+20 min' }));
      const lasts = screen.getByRole('group', { name: 'For' });
      fireEvent.click(within(lasts).getByRole('button', { name: '60 min' }));
      fireEvent.click(screen.getByRole('button', { name: 'Turn on' }));

      await waitFor(() =>
        expect(api.setBusyMode).toHaveBeenCalledWith({ extraMinutes: 20, forMinutes: 60 })
      );
      await waitFor(() =>
        expect(screen.queryByRole('button', { name: 'Turn on' })).not.toBeInTheDocument()
      );
    });

    it('shows the banner to a member who cannot change it, without the controls', async () => {
      useUserStore.setState({
        user: { businessSlug: 'acme', effectiveAccess: createEffectiveAccess('insights') },
      });
      api.listTickets.mockResolvedValue({
        tickets,
        serverTime,
        busyExtraMinutes: 10,
        busyUntil: '2026-11-19T10:20:00.000Z',
      });
      renderBoard();

      expect(await screen.findByText('Busy Mode: new orders get +10 min')).toBeInTheDocument();
      expect(screen.queryByRole('button', { name: 'Turn off' })).not.toBeInTheDocument();
      expect(screen.queryByRole('button', { name: 'Busy mode' })).not.toBeInTheDocument();
    });

    it('lets a member who runs orders switch it without being an admin', async () => {
      useUserStore.setState({
        user: { businessSlug: 'acme', effectiveAccess: createEffectiveAccess('insights') },
      });
      api.listTickets.mockResolvedValue({
        tickets,
        serverTime,
        canManageOrders: true,
        busyExtraMinutes: 10,
        busyUntil: '2026-11-19T10:20:00.000Z',
      });
      api.setBusyMode.mockResolvedValue({ busyExtraMinutes: 0, busyUntil: '' });
      renderBoard();

      fireEvent.click(await screen.findByRole('button', { name: 'Turn off' }));
      await waitFor(() =>
        expect(api.setBusyMode).toHaveBeenCalledWith({ extraMinutes: 0, forMinutes: undefined })
      );
      expect(screen.getByRole('button', { name: 'Busy mode' })).toBeInTheDocument();
    });
  });

  describe('order settings', () => {
    const saved = {
      enabled: true,
      labelMode: 'either',
      menuOrders: true,
      menuOrderTypes: ['pickup'],
      counterOrders: false,
      ordersPer15min: 0,
    };

    beforeEach(() => {
      api.getSettings.mockResolvedValue(saved);
      // As the server: the list goes up comma separated and comes back as a list.
      api.updateSettings.mockImplementation(
        async ({ menuOrderTypes, ...patch }: { menuOrderTypes?: string }) => ({
          ...saved,
          ...patch,
          ...(menuOrderTypes === undefined
            ? {}
            : { menuOrderTypes: menuOrderTypes.split(',').filter(Boolean) }),
        })
      );
    });

    it('saves each order setting with only what changed', async () => {
      renderBoard();
      fireEvent.click(await screen.findByRole('button', { name: 'Settings' }));

      const dineIn = await screen.findByRole('checkbox', { name: 'Dine-in' });
      await waitFor(() => expect(dineIn).toBeEnabled());
      fireEvent.click(dineIn);
      await waitFor(() =>
        expect(api.updateSettings).toHaveBeenCalledWith({ menuOrderTypes: 'pickup,dine_in' })
      );

      const counter = screen.getByRole('switch', { name: 'Counter order QR' });
      await waitFor(() => expect(counter).toBeEnabled());
      fireEvent.click(counter);
      await waitFor(() => expect(api.updateSettings).toHaveBeenCalledWith({ counterOrders: true }));

      const capacity = screen.getByRole('combobox', { name: 'Kitchen capacity' });
      await waitFor(() => expect(capacity).toBeEnabled());
      expect(capacity).toHaveTextContent('Off');
      fireEvent.click(capacity);
      fireEvent.click(screen.getByRole('option', { name: '8 orders per 15 min' }));
      await waitFor(() => expect(api.updateSettings).toHaveBeenCalledWith({ ordersPer15min: 8 }));

      const menu = screen.getByRole('switch', { name: 'Menu orders ring here' });
      await waitFor(() => expect(menu).toBeEnabled());
      fireEvent.click(menu);
      await waitFor(() => expect(api.updateSettings).toHaveBeenCalledWith({ menuOrders: false }));
    });

    it('sends an empty list when the last menu order type is unticked', async () => {
      renderBoard();
      fireEvent.click(await screen.findByRole('button', { name: 'Settings' }));

      const pickup = await screen.findByRole('checkbox', { name: 'Pickup' });
      await waitFor(() => expect(pickup).toBeEnabled());
      expect(pickup).toBeChecked();
      expect(screen.getByRole('checkbox', { name: 'Self-service' })).not.toBeChecked();
      fireEvent.click(pickup);

      await waitFor(() => expect(api.updateSettings).toHaveBeenCalledWith({ menuOrderTypes: '' }));
    });

    it('locks the order settings for a member who is not an admin', async () => {
      useUserStore.setState({
        user: { businessSlug: 'acme', effectiveAccess: createEffectiveAccess('insights') },
      });
      renderBoard();
      fireEvent.click(await screen.findByRole('button', { name: 'Settings' }));

      const menu = await screen.findByRole('switch', { name: 'Menu orders ring here' });
      await waitFor(() => expect(menu).toBeChecked());
      expect(menu).toBeDisabled();
      expect(screen.getByRole('checkbox', { name: 'Pickup' })).toBeDisabled();
      expect(screen.getByRole('switch', { name: 'Counter order QR' })).toBeDisabled();
      expect(screen.getByLabelText('Kitchen capacity')).toBeDisabled();
    });
  });

  it("saves the venue's ringtone", async () => {
    api.updateSettings.mockImplementation(async (patch: object) => ({
      enabled: true,
      labelMode: 'either',
      ringtone: 'bell',
      ...patch,
    }));
    renderBoard();
    fireEvent.click(await screen.findByRole('button', { name: 'Settings' }));

    const tone = await screen.findByRole('combobox', { name: 'Ringtone' });
    await waitFor(() => expect(tone).toBeEnabled());
    expect(tone).toHaveTextContent('Bell');
    fireEvent.click(tone);
    fireEvent.click(screen.getByRole('option', { name: 'Chime' }));

    await waitFor(() => expect(api.updateSettings).toHaveBeenCalledWith({ ringtone: 'chime' }));
    await waitFor(() => expect(tone).toHaveTextContent('Chime'));
  });
});
