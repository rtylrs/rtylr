import React from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';

const toastMock = vi.hoisted(() => ({ success: vi.fn(), error: vi.fn() }));
const state = vi.hoisted(() => ({
  combos: [] as { id: string; name: string; description?: string; price: number; items: { itemId: string; name?: string; qty: number }[] }[],
}));

vi.mock('sonner', () => ({ toast: toastMock }));

vi.mock('./useCombos', () => ({
  useCombos: () => ({ combos: state.combos, loading: false, error: null }),
}));

vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({ title, children }: { title: string; children: React.ReactNode }) => (
    <div>
      <h1>{title}</h1>
      {children}
    </div>
  ),
}));

import CombosScreen from './index';
import { switchLanguage } from '../../test/i18n';

describe('CombosScreen', () => {
  afterEach(() => {
    cleanup();
    state.combos = [];
    toastMock.success.mockReset();
    toastMock.error.mockReset();
  });

  it('renders the empty state in Arabic', async () => {
    await switchLanguage('ar');
    render(<CombosScreen />);

    expect(screen.getByRole('heading', { name: 'الوجبات المجمّعة' })).toBeTruthy();
    expect(screen.getByText('لا توجد وجبات مجمّعة بعد')).toBeTruthy();
  });

  it('translates the invalid combo error instead of showing the English message', async () => {
    await switchLanguage('ar');
    state.combos = [{ id: '', name: 'Broken', price: 5, items: [] }];
    render(<CombosScreen />);

    fireEvent.click(screen.getByRole('button', { name: 'إضافة إلى الطلب' }));

    expect(toastMock.error).toHaveBeenCalledWith('اختر وجبة مجمّعة صالحة قبل إضافتها.');
  });
});
