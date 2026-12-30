import type { ReactNode } from 'react';
import { act, cleanup, renderHook } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { useCaretStore, useChatsStore } from '@voxire/caret';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { clearTestBusinessToken, setTestBusinessToken } from '../../test/tokenHelper';
import { useEmployeeSessionStore, type Employee } from '../stores/employeeSessionStore';
import { useTerminalContextStore } from '../stores/terminalContextStore';
import { useUserStore } from '../stores/userStore';
import { useFreshCaretChat } from './useFreshCaretChat';

const person = (id: string): Employee => ({
  id,
  posUserId: `7${id}`,
  locationId: 3,
  name: `Person ${id}`,
  role: 'staff',
  capabilities: {
    canVoid: false,
    canRefund: false,
    canOpenDrawer: false,
    canApplyDiscount: false,
    maxDiscountPct: 0,
  },
});

function signIn(id: string): void {
  useEmployeeSessionStore.setState({ employee: person(id), isActive: true });
}
function signOut(): void {
  useEmployeeSessionStore.setState({ employee: null, isActive: false });
}

let queryClient: QueryClient;
let rerender: () => void;

/** An open chat with one message. */
function chat(): void {
  const { activeTabId, setSessionId, addMessage } = useCaretStore.getState();
  setSessionId('chat-1', activeTabId);
  addMessage({ id: 'm', role: 'user', blocks: [], content: 'Hello', createdAt: '' }, activeTabId);
  queryClient.setQueryData(['caret', 'sessions', 1, 20], [{ id: 'chat-1' }]);
  queryClient.setQueryData(['catalog'], 'kept');
  useChatsStore.getState().setRecent([{ id: 'chat-1', title: 'Hello', updatedAt: '' }]);
}

function expectFresh(): void {
  const { tabs, messages } = useCaretStore.getState();
  expect(tabs.map((tab) => tab.sessionId)).toEqual([null]);
  expect(messages).toEqual([]);
  expect(queryClient.getQueriesData({ queryKey: ['caret'] })).toEqual([]);
  expect(queryClient.getQueryData(['catalog'])).toBe('kept');
  expect(useChatsStore.getState().recent).toEqual([]);
}

beforeEach(() => {
  setTestBusinessToken(101);
  queryClient = new QueryClient();
  useUserStore.setState({ businessId: '101', userId: '1' });
  useTerminalContextStore.setState({ locationId: 3 });
  signIn('42');
  const wrapper = ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>
  );
  ({ rerender } = renderHook(() => useFreshCaretChat(), { wrapper }));
  act(chat);
});

afterEach(() => {
  cleanup();
  clearTestBusinessToken();
});

describe('useFreshCaretChat', () => {
  it('keeps the chat while the same person stays signed in', () => {
    rerender();
    act(() => signIn('42'));
    expect(useCaretStore.getState().messages).toHaveLength(1);
    expect(queryClient.getQueriesData({ queryKey: ['caret'] })).toHaveLength(1);
  });

  it('starts a fresh chat for the next person', () => {
    act(() => signIn('43'));
    expectFresh();
  });

  it('starts a fresh chat when a session ends, also for the same person', () => {
    act(signOut);
    expectFresh();
    act(chat);
    act(() => signIn('42'));
    expectFresh();
  });

  it.each([
    ['account', () => useUserStore.setState({ userId: '2' })],
    ['location', () => useTerminalContextStore.setState({ locationId: 4 })],
    ['business', () => setTestBusinessToken(102)],
  ])('starts a fresh chat when the %s changes', (_, change) => {
    act(change);
    rerender();
    expectFresh();
  });
});
