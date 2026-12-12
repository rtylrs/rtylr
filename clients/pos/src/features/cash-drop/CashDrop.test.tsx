import React from 'react';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';

const { toastMock } = vi.hoisted(() => ({
  toastMock: { success: vi.fn(), warning: vi.fn(), error: vi.fn() },
}));

vi.mock('sonner', () => ({ toast: toastMock }));

vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({ title, children }: { title: string; children: React.ReactNode }) => (
    <div>
      <h1>{title}</h1>
      {children}
    </div>
  ),
}));

import CashDropScreen from './index';
import { switchLanguage } from '../../test/i18n';

describe('CashDropScreen', () => {
  afterEach(() => {
    cleanup();
    vi.clearAllMocks();
  });

  it('labels the drawer actions in English', () => {
    render(<CashDropScreen />);

    expect(screen.getByRole('button', { name: 'Cash drop' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Paid out' })).toBeTruthy();
    expect(screen.getByText('None yet')).toBeTruthy();
  });

  it('renders in Arabic and translates the workflow validation error', async () => {
    await switchLanguage('ar');

    render(<CashDropScreen />);

    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('السحب النقدي والصرف النقدي');
    expect(screen.getByRole('button', { name: 'صرف نقدي' })).toBeTruthy();
    expect(screen.getByPlaceholderText('السبب')).toBeTruthy();

    // No terminal or employee is set, so the workflow rejects in English.
    fireEvent.click(screen.getByRole('button', { name: 'تسجيل' }));
    await waitFor(() =>
      expect(toastMock.error).toHaveBeenCalledWith(
        'اختر الجهاز وسجّل الدخول قبل تسجيل الحركات النقدية.',
      ),
    );
  });
});
