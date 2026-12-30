import React from 'react';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { createRoot } from 'react-dom/client';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { useCartStore } from '../../../../shared/stores/cartStore';
import { useSessionCloseQueueStore } from '../../../../shared/stores/sessionCloseQueueStore';
import { openTradeDrawer, resetTradeDrawer } from '../../../cash-drop/tradeFixture';
import RegisterSessionGate from '../../../open-session/RegisterSessionGate';
import OrderPanel from './index';

const navigate = vi.hoisted(() => vi.fn());
const success = vi.hoisted(() => vi.fn());
const failure = vi.hoisted(() => vi.fn());
const put = vi.hoisted(() => vi.fn());
const post = vi.hoisted(() => vi.fn());
vi.mock('react-router-dom', () => ({ useNavigate: () => navigate, useLocation: () => ({ pathname: '/' }) }));
vi.mock('sonner', () => ({ toast: { success, error: failure } }));
vi.mock('../../../../shared/components/OfflineBadge', () => ({ default: () => null }));
vi.mock('@voxire/api', async original => ({
  ...(await original<typeof import('@voxire/api')>()),
  createRestRouteClient: () => ({ put, post }),
}));

const current = vi.fn<() => Promise<Response>>();
const ticket = vi.fn<() => Promise<Response>>();
const create = vi.fn<(options?: RequestInit) => Promise<Response>>();
const verified = () => Response.json({ has_open_session: true, session: { id: '10', location_id: '1' } });
const cart = useCartStore;
function complete() {
  render(<OrderPanel />);
  fireEvent.click(screen.getByRole('button', { name: /Complete Order/ }));
}

beforeEach(() => {
  vi.clearAllMocks();
  resetTradeDrawer();
  openTradeDrawer();
  cart.getState().replaceItemsFromProducts([{ productId: 3, name: 'Coffee', unitPrice: 4 }]);
  current.mockImplementation(async () => verified());
  create.mockImplementation(async () => Response.json({ order_id: '78' }));
  ticket.mockImplementation(async () => Response.json({ order: { id: '55', session_id: '10', location_id: '1' } }));
  put.mockResolvedValue({ isOk: () => true, value: { success: true } });
  post.mockResolvedValue({ isOk: () => true, value: { orderId: 78 } });
  vi.stubGlobal('fetch', async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    if (url.endsWith('/sessions/current')) return current();
    if (url.endsWith('/orders/55')) return ticket();
    if (url.endsWith('/orders') && init?.method === 'POST') return create(init);
    throw new Error('Unexpected request');
  });
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  cart.getState().clearCart();
  resetTradeDrawer();
});

it.each(['create', 'combo', 'resume'])('blocks %s behind a matching close', async mode => {
  if (mode === 'resume') cart.getState().setServerOrderId(55);
  if (mode === 'combo') cart.getState().addItem({ productId: 1, comboId: 8, name: 'Set', unitPrice: 8 });
  useSessionCloseQueueStore.getState().enqueue({ sessionId: 10, closingFloat: 11 });
  complete();
  await waitFor(() => expect(failure).toHaveBeenCalledOnce());
  expect(create).not.toHaveBeenCalled();
  expect(post).not.toHaveBeenCalled();
  expect(put).not.toHaveBeenCalled();
  expect(cart.getState().items.length).toBeGreaterThan(0);
});

it.each(['create', 'combo', 'resume'])('pins the original business on %s', async mode => {
  if (mode === 'resume') cart.getState().setServerOrderId(55);
  if (mode === 'combo') cart.getState().addItem({ productId: 1, comboId: 8, name: 'Set', unitPrice: 8 });
  complete();
  await waitFor(() => expect(navigate).toHaveBeenCalledWith('/orders'));
  const options = mode === 'create' ? create.mock.calls[0][0] :
    mode === 'combo' ? post.mock.calls[0][2] : put.mock.calls[0][2];
  expect(new Headers(options.headers).get('X-Business-Id')).toBe('101');
  expect(ticket).toHaveBeenCalledTimes(mode === 'resume' ? 1 : 0);
  expect(current).toHaveBeenCalled();
  expect(cart.getState().items).toHaveLength(0);
});

it.each([{ id: '55', session_id: '99' }, { id: '55', location_id: '2' }, { id: '56' }, { id: '55', owner_id: '202' }, null])(
  'rejects a conflicting or unreadable saved ticket %j', async order => {
    cart.getState().setServerOrderId(55);
    ticket.mockImplementationOnce(async () => order ? Response.json({ order }) : Response.json({}, { status: 403 }));
    complete();
    await waitFor(() => expect(failure).toHaveBeenCalledOnce());
    expect(put).not.toHaveBeenCalled();
    expect(cart.getState().serverOrderId).toBe(55);
  }
);

const paidTicket = (total: number) => async () => Response.json({
  order: {
    id: '55', owner_id: '101', session_id: '10', location_id: '1', order_number: 'ORD-55',
    status: 'paid', payment_status: 'paid', payment_method: 'cash', total, amount_paid: total,
    items: [{ id: '1', menu_item_id: '3', name: 'Coffee', quantity: 1, unit_price: total, total }],
  },
});

it.each([4, 358_000])('closes a cart that is already paid instead of saving it (%d)', async price => {
  cart.getState().replaceItemsFromProducts([{ productId: 3, name: 'Coffee', unitPrice: price }]);
  cart.getState().setServerOrderId(55);
  ticket.mockImplementation(paidTicket(price));
  complete();
  await waitFor(() => expect(cart.getState().items).toHaveLength(0));
  expect(cart.getState().serverOrderId).toBeNull();
  expect(put).not.toHaveBeenCalled();
  expect(navigate).not.toHaveBeenCalled();
  expect(success).toHaveBeenCalledWith(expect.stringContaining('already paid'));
});

it('leaves a cart that was changed after it was paid to the cashier', async () => {
  cart.getState().addItem({ productId: 9, name: 'Cake', unitPrice: 6 });
  cart.getState().setServerOrderId(55);
  ticket.mockImplementation(paidTicket(4));
  complete();
  expect((await screen.findByRole('alert')).textContent).toContain('ORD-55');
  expect(put).not.toHaveBeenCalled();
  expect(cart.getState().items).toHaveLength(2);
  expect(cart.getState().serverOrderId).toBe(55);
  fireEvent.click(screen.getByRole('button', { name: 'Start a new order' }));
  expect(cart.getState().items).toHaveLength(0);
});

it('does not attach a drawer or location to a known sessionless ticket', async () => {
  cart.getState().setServerOrderId(55);
  ticket.mockImplementationOnce(async () => Response.json({ order: { id: '55' } }));
  complete();
  await waitFor(() => expect(put).toHaveBeenCalledOnce());
  expect(put.mock.calls[0][1]).toMatchObject({ orderId: 55, sessionId: 0, locationId: 0 });
});

it('never clears a successor cart or navigates on a late success', async () => {
  let finish!: () => void;
  create.mockImplementationOnce(() => new Promise<Response>(done => {
    finish = () => done(Response.json({ order_id: '78' }));
  }));
  complete();
  await waitFor(() => expect(create).toHaveBeenCalledOnce());
  await act(async () => {
    openTradeDrawer(11);
    cart.getState().replaceItemsFromProducts([{ productId: 2, name: 'Tea', unitPrice: 2 }]);
    finish();
  });
  expect(cart.getState().items[0].name).toBe('Tea');
  expect(navigate).not.toHaveBeenCalled();
  expect(success).not.toHaveBeenCalled();
  expect(failure).not.toHaveBeenCalled();
});

// React shows the button before it runs the screen's effects. A tap in that
// moment was refused with "Could not verify this drawer", most often on a busy
// till, so the click here lands as soon as the button is in the page.
it('takes Complete Order the moment the button appears', async () => {
  const env = globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const actEnvironment = env.IS_REACT_ACT_ENVIRONMENT;
  let host: HTMLDivElement | undefined;
  let root: ReturnType<typeof createRoot> | undefined;
  let observer: MutationObserver | undefined;
  try {
    env.IS_REACT_ACT_ENVIRONMENT = false;
    const page = document.body.appendChild(document.createElement('div'));
    host = page;
    root = createRoot(page);
    const clicked = new Promise<void>(done => {
      observer = new MutationObserver(() => {
        const button = Array.from(page.querySelectorAll('button')).find(b => /Complete Order/.test(b.textContent ?? ''));
        if (!button) return;
        observer?.disconnect();
        button.click();
        done();
      });
      observer.observe(page, { childList: true, subtree: true });
    });
    root.render(<OrderPanel />);
    await clicked;
    await waitFor(() => expect(navigate).toHaveBeenCalledWith('/orders'));
    expect(create).toHaveBeenCalledOnce();
    expect(failure).not.toHaveBeenCalled();
    expect(cart.getState().items).toHaveLength(0);
  } finally {
    observer?.disconnect();
    root?.unmount();
    host?.remove();
    env.IS_REACT_ACT_ENVIRONMENT = actEnvironment;
  }
});

it.each(['10', '11'])('handles focus during order creation when discovery returns drawer %s', async id => {
  let finish!: () => void;
  create.mockImplementationOnce(() => new Promise<Response>(done => {
    finish = () => done(Response.json({ order_id: '78' }));
  }));
  render(<RegisterSessionGate><OrderPanel /></RegisterSessionGate>);
  fireEvent.click(await screen.findByRole('button', { name: /Complete Order/ }));
  await waitFor(() => expect(create).toHaveBeenCalledOnce());
  current.mockResolvedValueOnce(Response.json({ has_open_session: true, session: { id, location_id: '1' } }));
  await act(async () => { fireEvent(window, new Event('focus')); });
  expect(current).toHaveBeenCalledTimes(3);
  await act(async () => { finish(); });
  if (id === '10') {
    expect(navigate).toHaveBeenCalledWith('/orders');
    expect(cart.getState().items).toHaveLength(0);
  } else {
    expect(navigate).not.toHaveBeenCalled();
    expect(cart.getState().items).toHaveLength(1);
  }
});
