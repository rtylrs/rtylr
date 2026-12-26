import { activeCloseScope } from '../close-session/closeIdentity';
import { signInForClose } from '../close-session/closeTestIdentity';
import { clearTestBusinessToken } from '../../test/tokenHelper';
import { adoptDrawer } from '../open-session/registerDiscovery';
import { rememberCashAccess } from '../open-session/drawerAccess';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import React from 'react';
import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const { useOfflineQueueMock } = vi.hoisted(() => ({ useOfflineQueueMock: vi.fn() }));

vi.mock('sonner', () => ({ toast: { success: vi.fn(), warning: vi.fn(), error: vi.fn() } }));

vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({
    title,
    subtitle,
    actions,
    children,
  }: {
    title: string;
    subtitle?: string;
    actions?: React.ReactNode;
    children: React.ReactNode;
  }) => (
    <div>
      <h1>{title}</h1>
      {subtitle && <p>{subtitle}</p>}
      <div>{actions}</div>
      {children}
    </div>
  ),
}));

vi.mock('./useOfflineQueue', () => ({ useOfflineQueue: () => useOfflineQueueMock() }));

import OfflineQueueScreen from './index';
import { switchLanguage } from '../../test/i18n';

const noop = vi.fn();

describe('OfflineQueueScreen', () => {
  beforeEach(() => {
    signInForClose(10, '7');
    const scope = activeCloseScope();
    if (!scope) throw new Error('Missing PIN fixture');
    adoptDrawer(scope);
    rememberCashAccess(scope, 'USD');
    useCashDrawerStore.setState({ cashReadable: true });
    useOfflineQueueMock.mockReturnValue({
      queue: [
        {
          id: 'o1',
          queuedAt: '2026-12-05T08:00:00Z',
          retries: 1,
          status: 'failed',
          order: {
            items: [
              { unitPrice: 2, quantity: 1 },
              { unitPrice: 3, quantity: 1 },
            ],
          },
        },
      ],
      sessionCloseQueue: [],
      cashMovementQueue: [
        {
          id: 'c1',
          queuedAt: '2026-12-05T08:00:00Z',
          retries: 0,
          status: 'pending',
          action: 'paid_out',
          sessionId: 10, locationId: 4, businessId: '101', userId: '7',
          payload: {
            session_id: 10, branch_id: 4, employee_id: 7, amount: 4, reason: 'small_purchase', note: 'Milk',
            client_entry_id: 'recorded-cash-1',
          },
        },
      ],
      stockUseQueue: [],
      totalQueued: 2,
      online: false,
      retry: noop,
      retrySessionClose: noop,
      retryCashMovement: noop,
      flush: noop,
      clear: noop,
    });
  });

  afterEach(() => { cleanup(); clearTestBusinessToken(); });

  it('describes queued entries in English', () => {
    render(<OfflineQueueScreen />);

    expect(screen.getByText('Order · 2 items')).toBeTruthy();
    expect(screen.getByText('Cash movement · paid out')).toBeTruthy();
    expect(screen.getByText('Small purchase')).toBeTruthy();
    expect(screen.getByText('Milk')).toBeTruthy();
    expect(screen.getByText('Offline')).toBeTruthy();
  });

  it('names a queued expense', () => {
    const queue = useOfflineQueueMock();
    const queued = queue.cashMovementQueue[0];
    useOfflineQueueMock.mockReturnValue({ ...queue, cashMovementQueue: [{ ...queued, action: 'expense' }] });
    render(<OfflineQueueScreen />);

    expect(screen.getByText('Cash movement · expense')).toBeTruthy();
  });

  it('renders in Arabic with Arabic plural forms', async () => {
    await switchLanguage('ar');

    render(<OfflineQueueScreen />);

    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('قائمة الانتظار دون اتصال');
    expect(screen.getByText('طلب · صنفان')).toBeTruthy();
    expect(screen.getByText(/حركة نقدية · .*صرف نقدي/)).toBeTruthy();
    expect(screen.getByText(/فشل/)).toBeTruthy();
    expect(screen.getAllByRole('button', { name: 'إعادة المحاولة' })).toHaveLength(2);
  });
});
