import React from 'react';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { switchLanguage } from '../../test/i18n';

const capabilities = vi.hoisted(() => ({ canApplyDiscount: true, maxDiscountPct: 100, discountLimitZero: false }));
const { flag, discountOrder } = vi.hoisted(() => ({ flag: { on: false }, discountOrder: vi.fn() }));

const getOrderDetail = vi.hoisted(() => async () => ({ order: { id: '7', total: 20 } }));

vi.mock('@voxire/api', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/api')>()),
  createOneKitClient: () => ({ discountOrder, getOrderDetail }),
}));
vi.mock('@voxire/config', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/config')>()),
  useFeatureFlag: () => flag.on,
}));
vi.mock('../../shared/services/reasons/useReasonList', () => ({
  useReasonList: () => ({
    list: { kind: 'discount', reasons: [{ code: 'regular_customer' }, { code: 'promotion' }] },
    loading: false,
    failed: false,
  }),
}));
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
  capabilities.maxDiscountPct = 100;
  capabilities.discountLimitZero = false;
  flag.on = false;
  discountOrder.mockReset();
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

  it('tells a cashier whose limit is 0 that a manager can set one, and offers no discount', async () => {
    capabilities.canApplyDiscount = false;
    capabilities.maxDiscountPct = 0;
    capabilities.discountLimitZero = true;
    await switchLanguage('ar');
    render(<DiscountScreen />);

    expect(screen.getByRole('status').textContent).toBe(
      'حدّ الخصم لديك 0، لذا لا يمكنك تطبيق خصومات. اطلب من المدير تحديد حدّ.'
    );
    expect(screen.queryByLabelText('الخصم (٪)')).toBeNull();
  });

  it("sends the owner's reason and the note when the Register is on", async () => {
    flag.on = true;
    discountOrder.mockResolvedValue({});
    render(<DiscountScreen />);
    fireEvent.change(screen.getByLabelText('Discount %'), { target: { value: '10' } });
    const apply = screen.getByRole('button', { name: 'Apply 10%' });
    expect(apply).toHaveProperty('disabled', true);

    fireEvent.click(screen.getByRole('radio', { name: 'Other' }));
    expect(apply).toHaveProperty('disabled', true);
    fireEvent.change(screen.getByLabelText('Note (required)'), { target: { value: ' Birthday ' } });
    await waitFor(() => expect(apply).toHaveProperty('disabled', false));
    fireEvent.click(screen.getByRole('radio', { name: 'Promotion' }));
    fireEvent.click(apply);

    await waitFor(() => expect(discountOrder).toHaveBeenCalledTimes(1));
    expect(discountOrder).toHaveBeenCalledWith({
      orderId: '7',
      discountType: 'percent',
      discountValue: 10,
      reason: 'promotion',
      note: 'Birthday',
    });
  });

  it('keeps the free text reason while the Register is off', () => {
    render(<DiscountScreen />);
    expect(screen.queryByRole('radio')).toBeNull();
    expect(screen.getByLabelText('Reason')).toBeTruthy();
  });
});
