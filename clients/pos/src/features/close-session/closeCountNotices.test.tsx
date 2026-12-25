import React from 'react';
import { Toaster } from 'sonner';
import { act, cleanup, fireEvent, render, renderHook, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
import { useTerminalContextStore } from '../../shared/stores/terminalContextStore';
import { clearTestBusinessToken } from '../../test/tokenHelper';
import { countDifferences } from './closeCounts';
import { activeCloseScope } from './closeIdentity';
import { signInForClose } from './closeTestIdentity';
import { useCloseCountNotices } from './useCloseCountNotices';

const store = useSessionCloseQueueStore;

beforeEach(() => {
  clearTestBusinessToken();
  signInForClose(42);
  store.setState({ queue: [], receipts: [] });
});

afterEach(() => {
  cleanup();
  clearTestBusinessToken();
});

describe('private close receipts', () => {
  it('shows only a neutral difference until the operator dismisses it', async () => {
    const scope = activeCloseScope();
    if (!scope) throw new Error('Missing original PIN');
    const receipt = { id: crypto.randomUUID(), scope, countedAt: new Date().toISOString() };
    store.getState().recordReceipt({ ...receipt, kind: 'replay' });
    store.getState().recordReceipt({ ...receipt, id: crypto.randomUUID(), kind: 'difference' });
    renderHook(useCloseCountNotices);
    render(<Toaster />);
    const title = 'This register was already closed with another count';
    expect(await screen.findByText(title)).toBeTruthy();
    expect(screen.queryByText(/Sara|Count sent|The server has/)).toBeNull();
    act(() => useTerminalContextStore.getState().setTerminalContext(5, 2));
    await waitFor(() => expect(screen.queryByText(title)).toBeNull());
    act(() => useTerminalContextStore.getState().setTerminalContext(4, 2));
    fireEvent.click(await screen.findByRole('button', { name: 'OK' }));
    expect(store.getState().receipts).toMatchObject([{ kind: 'replay' }]);
  });

  it.each(['cashier', 'manager', 'admin', 'owner'])('does not let another %s see or dismiss a receipt', (role) => {
    const scope = activeCloseScope();
    if (!scope) throw new Error('Missing original PIN');
    store.getState().recordReceipt({ id: crypto.randomUUID(), scope, kind: 'difference', countedAt: new Date().toISOString() });
    const { result } = renderHook(useCloseCountNotices);
    expect(result.current).toHaveLength(1);
    const [notice] = result.current;
    const { employee } = useEmployeeSessionStore.getState();
    if (!employee) throw new Error('Missing employee');
    act(() => useEmployeeSessionStore.setState({ employee: { ...employee, role, id: '11' } }));
    expect(result.current).toEqual([]);
    act(() => store.getState().dismissCountNotice(notice.id));
    act(() => useEmployeeSessionStore.setState({ employee }));
    expect(result.current).toEqual([notice]);
    act(() => useTerminalContextStore.getState().setTerminalContext(8, 2));
    expect(result.current).toEqual([]);
    act(() => useTerminalContextStore.getState().setTerminalContext(4, 2));
    expect(result.current).toEqual([notice]);
    act(() => useEmployeeSessionStore.getState().endSession());
    expect(result.current).toEqual([]);
  });

  it('leaves ambiguous legacy amounts off screen and intact for recovery', async () => {
    const key = 'pos-session-close-queue:101';
    const raw = JSON.stringify({ state: { countNotices: [{ id: 'old', differences: [{ sent: 150, recorded: 90 }] }] } });
    localStorage.setItem(key, raw);
    await store.persist.rehydrate();
    const { result } = renderHook(useCloseCountNotices);
    expect(result.current).toEqual([]);
    expect(localStorage.getItem(key)).toEqual(raw);
  });

  it('compares each currency, and takes one left out on both sides as the same', () => {
    const sent = { id: '10', closingFloat: 3.075, counts: [{ currency: 'LBP', counted: 895000 }] };
    expect(
      countDifferences(sent, [
        { currency: 'KWD', expected: 3, counted: 3.075 },
        { currency: 'LBP', expected: 0, counted: 895000 },
        { currency: 'EUR', expected: 5 },
      ])
    ).toEqual([]);
    expect(countDifferences(sent, [{ currency: 'KWD', expected: 3, counted: 3.074 }])).toEqual([
      { currency: 'KWD', sent: 3.075, recorded: 3.074 },
    ]);
  });
});
