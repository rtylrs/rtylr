import React from 'react';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { switchLanguage } from '../../test/i18n';

const navigate = vi.hoisted(() => vi.fn());
vi.mock('react-router-dom', () => ({ useNavigate: () => navigate }));
vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({ title, children }: { title: string; children: React.ReactNode }) => (
    <div>
      <h1>{title}</h1>
      {children}
    </div>
  ),
}));
vi.mock('../../shared/hooks/useCapabilities', () => ({
  useCapabilities: () => ({
    role: 'cashier',
    canVoid: false,
    canRefund: true,
    canApplyDiscount: true,
  }),
}));

import OverrideScreen from './index';

afterEach(() => cleanup());

describe('manager actions screen', () => {
  it('names the role and the actions in Arabic', async () => {
    await switchLanguage('ar');
    render(<OverrideScreen />);

    expect(screen.getByRole('heading', { name: 'إجراءات المدير' })).toBeTruthy();
    expect(screen.getByText('\u2068cashier\u2069')).toBeTruthy();
    expect(screen.getByText(/تتطلب الإجراءات المقفلة/)).toBeTruthy();
    expect(screen.getByRole('button', { name: 'إجراء استرداد' })).toHaveProperty('disabled', false);
    expect(screen.getByRole('button', { name: 'إبطال طلب' })).toHaveProperty('disabled', true);
  });

  it('takes a refund to Past, where each paid order has its Refund button', async () => {
    await switchLanguage('en');
    render(<OverrideScreen />);

    fireEvent.click(screen.getByRole('button', { name: 'Process refund' }));
    expect(navigate).toHaveBeenCalledWith('/orders?view=past');
  });
});
