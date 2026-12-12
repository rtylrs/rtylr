import React from 'react';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { switchLanguage } from '../../test/i18n';

const capabilities = vi.hoisted(() => ({ canApplyDiscount: true, maxDiscountPct: 0 }));

vi.mock('@voxire/api', () => ({ createOneKitClient: () => ({ discountOrder: vi.fn() }) }));
vi.mock('react-router-dom', () => ({
  useParams: () => ({ orderId: '7' }),
  useNavigate: () => vi.fn(),
}));
vi.mock('sonner', () => ({ toast: { success: vi.fn(), error: vi.fn() } }));
vi.mock('../../layouts/ScreenLayout', () => ({
  default: ({
    title,
    subtitle,
    children,
  }: {
    title: string;
    subtitle?: string;
    children: React.ReactNode;
  }) => (
    <div>
      <h1>{title}</h1>
      <p>{subtitle}</p>
      {children}
    </div>
  ),
}));
vi.mock('../../shared/hooks/useCapabilities', () => ({ useCapabilities: () => capabilities }));

import DiscountScreen from './index';

afterEach(() => {
  cleanup();
  capabilities.canApplyDiscount = true;
});

describe('discount screen', () => {
  it('renders the form in Arabic', async () => {
    await switchLanguage('ar');
    render(<DiscountScreen />);

    expect(screen.getByRole('heading', { name: 'تطبيق خصم' })).toBeTruthy();
    expect(screen.getByText('الطلب رقم ⁨7⁩')).toBeTruthy();
    expect(screen.getByLabelText('الخصم (٪)')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'مبلغ ثابت' }));
    expect(screen.getByLabelText('المبلغ')).toBeTruthy();
  });

  it('tells a cashier without the capability what they cannot do, in Arabic', async () => {
    capabilities.canApplyDiscount = false;
    await switchLanguage('ar');
    render(<DiscountScreen />);

    expect(screen.getByText(/ليست لديك صلاحية ⁨تطبيق الخصومات⁩/)).toBeTruthy();
  });
});
