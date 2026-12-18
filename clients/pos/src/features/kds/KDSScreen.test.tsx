import React from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import type { KDSOrder } from './useKDSOrders';

const setStatusMock = vi.hoisted(() => vi.fn());
const ordersState = vi.hoisted(() => ({ orders: [] as KDSOrder[] }));

vi.mock('./useKDSOrders', () => ({
  useKDSOrders: () => ({
    orders: ordersState.orders,
    loading: false,
    error: null,
    setStatus: setStatusMock,
  }),
}));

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
      <p>{subtitle}</p>
      <div>{actions}</div>
      {children}
    </div>
  ),
}));

import KDSScreen from './index';
import { navigationStep } from './kdsNavigation';
import { switchLanguage } from '../../test/i18n';

const ticket = (id: string, status: KDSOrder['status']): KDSOrder => ({
  id,
  number: id,
  station: 'Grill',
  status,
  createdAt: new Date().toISOString(),
  items: [{ id: `${id}-1`, orderId: id, name: 'Burger', qty: 2 }],
});

describe('KDSScreen', () => {
  afterEach(() => {
    cleanup();
    setStatusMock.mockReset();
    ordersState.orders = [];
  });

  it('labels each bump button by the ticket status', () => {
    ordersState.orders = [ticket('1', 'new'), ticket('2', 'cooking'), ticket('3', 'ready')];
    render(<KDSScreen />);

    expect(screen.getByRole('button', { name: 'Start Preparing' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Mark Ready' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Mark Served' })).toBeTruthy();
  });

  it('shows the order note and item notes on the ticket', () => {
    const withNotes = ticket('1', 'new');
    withNotes.note = 'Nut allergy';
    withNotes.items[0].notes = 'no pickles';
    ordersState.orders = [withNotes, ticket('2', 'new')];
    render(<KDSScreen />);

    expect(screen.getAllByRole('note').map((box) => box.textContent)).toEqual(['Order note: Nut allergy']);
    expect(screen.getByText('no pickles')).toBeTruthy();
  });

  it('renders the kitchen display in Arabic', async () => {
    await switchLanguage('ar');
    ordersState.orders = [ticket('1', 'new')];
    render(<KDSScreen />);

    expect(screen.getByRole('heading', { name: 'شاشة المطبخ' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'بدء التحضير' })).toBeTruthy();
    expect(screen.getByRole('option', { name: 'كل المحطات' })).toBeTruthy();
  });

  it('shows the empty state in Arabic', async () => {
    await switchLanguage('ar');
    render(<KDSScreen />);

    expect(screen.getByText('لا توجد تذاكر نشطة')).toBeTruthy();
  });

  it('moves the selection with the arrow keys and bumps it with Enter', () => {
    ordersState.orders = [ticket('1', 'new'), ticket('2', 'new')];
    render(<KDSScreen />);

    fireEvent.keyDown(window, { key: 'ArrowRight' });
    fireEvent.keyDown(window, { key: 'Enter' });

    expect(setStatusMock).toHaveBeenCalledWith('2', 'cooking');
  });
});

describe('navigationStep', () => {
  it('steps forward, back, or not at all', () => {
    expect(navigationStep('ArrowRight')).toBe(1);
    expect(navigationStep('ArrowDown')).toBe(1);
    expect(navigationStep('ArrowLeft')).toBe(-1);
    expect(navigationStep('ArrowUp')).toBe(-1);
    expect(navigationStep('Enter')).toBe(0);
  });

  it('moves toward the arrow on screen when tickets flow right to left', () => {
    expect(navigationStep('ArrowLeft', 'rtl')).toBe(1);
    expect(navigationStep('ArrowRight', 'rtl')).toBe(-1);
    expect(navigationStep('ArrowDown', 'rtl')).toBe(1);
    expect(navigationStep('ArrowUp', 'rtl')).toBe(-1);
  });
});
