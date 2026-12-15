import { afterEach, describe, expect, it, vi } from 'vitest';
import { createOneKitFetch, setRequestHeaderProvider } from '@voxire/api';
import { useEmployeeSessionStore, type Employee } from '../../stores/employeeSessionStore';
import {
  OPERATOR_TOKEN_HEADER,
  changesAnOrder,
  operatorTokenHeader,
  sendOperatorTokenOnOrderChanges,
} from './operatorToken';

function signIn(operatorToken: string | null): void {
  const employee: Employee = {
    id: '42',
    posUserId: '420',
    locationId: 3,
    name: 'Rania',
    role: 'cashier',
    capabilities: {
      canVoid: true,
      canRefund: true,
      canOpenDrawer: true,
      canApplyDiscount: true,
      maxDiscountPct: 10,
    },
    operatorToken,
  };
  useEmployeeSessionStore.setState({ employee: operatorToken === null ? null : employee });
}

describe('the PIN employee token on order changes', () => {
  afterEach(() => {
    setRequestHeaderProvider('pos', null);
    signIn(null);
    vi.restoreAllMocks();
  });

  it('counts writes under /pos/orders as order changes, and nothing else', () => {
    expect(changesAnOrder({ method: 'POST', path: '/pos/orders/v1/orders/7/void' })).toBe(true);
    expect(changesAnOrder({ method: 'PUT', path: '/pos/orders/7/resume' })).toBe(true);
    expect(changesAnOrder({ method: 'POST', path: '/pos/orders/refunds/v1/orders/7/refund' })).toBe(
      true
    );
    expect(changesAnOrder({ method: 'GET', path: '/pos/orders/v1/orders' })).toBe(false);
    expect(changesAnOrder({ method: 'POST', path: '/pos/cash/v1/movements' })).toBe(false);
  });

  it('names no one when no one signed in with a PIN', () => {
    expect(operatorTokenHeader()).toBeUndefined();
    signIn('');
    expect(operatorTokenHeader()).toBeUndefined();
    signIn('pin-token');
    expect(operatorTokenHeader()).toEqual({ [OPERATOR_TOKEN_HEADER]: 'pin-token' });
  });

  it('sends the token on an order change and not on a read', async () => {
    const sent: (string | null)[] = [];
    vi.spyOn(globalThis, 'fetch').mockImplementation(async (_input, init) => {
      sent.push(new Headers(init?.headers).get(OPERATOR_TOKEN_HEADER));
      return new Response('{}', { status: 200 });
    });
    signIn('pin-token');
    sendOperatorTokenOnOrderChanges();
    const send = createOneKitFetch('pos');

    await send('https://api.test.com/pos/orders/v1/orders/7/void', { method: 'POST' });
    await send('https://api.test.com/pos/orders/v1/orders/7');
    await send('https://api.test.com/pos/cash/v1/movements', { method: 'POST' });

    expect(sent).toEqual(['pin-token', null, null]);
  });
});
