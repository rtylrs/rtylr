import React from 'react';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const { useGiftCardsMock, toastMock } = vi.hoisted(() => ({
  useGiftCardsMock: vi.fn(),
  toastMock: { success: vi.fn(), warning: vi.fn(), error: vi.fn() },
}));

vi.mock('@voxire/api', () => ({
  createOneKitClient: () => ({ listOrders: vi.fn().mockResolvedValue({ orders: [] }) }),
}));

vi.mock('sonner', () => ({ toast: toastMock }));

vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({
    title,
    actions,
    children,
  }: {
    title: string;
    actions?: React.ReactNode;
    children: React.ReactNode;
  }) => (
    <div>
      <h1>{title}</h1>
      <div>{actions}</div>
      {children}
    </div>
  ),
}));

vi.mock('./useGiftCards', () => ({ useGiftCards: () => useGiftCardsMock() }));

import GiftCardsScreen from './index';
import { switchLanguage } from '../../test/i18n';

describe('GiftCardsScreen', () => {
  beforeEach(() => {
    useGiftCardsMock.mockReturnValue({
      cards: [
        { id: '1', code: 'GC-AAAA-BBBB', balance: 20, active: true, issuedAt: '2026-12-01T00:00:00Z' },
      ],
      issue: vi.fn(),
      redeem: vi.fn(),
      checkBalance: vi.fn().mockResolvedValue(null),
      refresh: vi.fn().mockResolvedValue(undefined),
    });
  });

  afterEach(() => {
    cleanup();
    vi.clearAllMocks();
  });

  it('lists cards in English', async () => {
    render(<GiftCardsScreen />);

    expect(await screen.findByText('ACTIVE')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Balance' })).toBeTruthy();
  });

  it('renders in Arabic and reports a missing card in Arabic', async () => {
    await switchLanguage('ar');

    render(<GiftCardsScreen />);

    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('بطاقات الهدايا');
    expect(await screen.findByText('مفعّلة')).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: 'الرصيد' }));
    fireEvent.change(screen.getByPlaceholderText('رمز بطاقة الهدية'), {
      target: { value: 'GC-ZZZZ-ZZZZ' },
    });
    fireEvent.click(screen.getByRole('button', { name: 'الاستعلام عن الرصيد' }));
    await waitFor(() => expect(screen.getByText('لم يتم العثور على البطاقة')).toBeTruthy());

    fireEvent.click(screen.getByRole('button', { name: 'استخدام' }));
    fireEvent.click(screen.getByRole('button', { name: 'تحقق' }));
    await waitFor(() =>
      expect(toastMock.error).toHaveBeenCalledWith('لم يتم العثور على بطاقة الهدية'),
    );
  });
});
