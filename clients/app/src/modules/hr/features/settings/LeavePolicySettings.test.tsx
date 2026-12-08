import React from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import { createInstance } from 'i18next';
import { I18nextProvider } from 'react-i18next';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import hrCommon from '../../locales/en/hrCommon.json';
import hrLeave from '../../locales/en/hrLeave.json';

const mocks = vi.hoisted(() => ({
  useListLeaveTypes: vi.fn(),
  createMutate: vi.fn(),
  refetch: vi.fn(),
}));

vi.mock('@voxire/components', () => ({
  HelmetContainer: () => null,
}));

vi.mock('sonner', () => ({
  toast: { success: vi.fn(), error: vi.fn() },
}));

vi.mock('../../shared/hooks/queries/useLeave', () => ({
  useListLeaveTypes: mocks.useListLeaveTypes,
  useCreateLeaveType: () => ({ mutate: mocks.createMutate, isPending: false }),
}));

import LeavePolicySettings from './LeavePolicySettings';

async function renderPage() {
  const i18n = createInstance();
  await i18n.init({
    lng: 'en',
    resources: { en: { hrCommon: { hrCommon, hrLeave } } },
  });
  return render(
    <I18nextProvider i18n={i18n}>
      <LeavePolicySettings />
    </I18nextProvider>
  );
}

describe('LeavePolicySettings', () => {
  beforeEach(() => {
    mocks.useListLeaveTypes.mockReset();
    mocks.createMutate.mockReset();
    mocks.refetch.mockReset();
  });

  it('lists existing leave policies with allowance, carryover, notice, and created date', async () => {
    mocks.useListLeaveTypes.mockReturnValue({
      data: [
        {
          id: '10',
          name: 'Annual Leave 2026',
          isPaid: true,
          requiresApproval: true,
          accrualRule: 'annual',
          accrualAmount: 15,
          maxCarryoverDays: 5,
          minNoticeDays: 3,
          createdAt: '1767225600',
        },
        {
          id: '11',
          name: 'Unpaid Leave',
          isPaid: false,
          requiresApproval: false,
          accrualRule: 'annual',
          accrualAmount: 10,
          maxCarryoverDays: 0,
          minNoticeDays: 0,
        },
      ],
      isLoading: false,
      isError: false,
      isFetching: false,
      refetch: mocks.refetch,
    });

    await renderPage();

    expect(screen.getByText('Annual Leave 2026')).toBeVisible();
    expect(screen.getByText('15 days/year')).toBeVisible();
    expect(screen.getByText('Max carryover: 5 days')).toBeVisible();
    expect(screen.getByText('Min notice: 3 days')).toBeVisible();
    expect(screen.getByText('Created 2026-01-01')).toBeVisible();
    expect(screen.getByText('Unpaid Leave')).toBeVisible();
    expect(screen.getByText(hrLeave.policies.unpaidLeave)).toBeVisible();
  });

  it('shows a retryable error when loading existing leave policies fails', async () => {
    mocks.useListLeaveTypes.mockReturnValue({
      data: undefined,
      isLoading: false,
      isError: true,
      isFetching: false,
      refetch: mocks.refetch,
    });

    await renderPage();

    fireEvent.click(screen.getByRole('button', { name: hrCommon.retry }));
    expect(mocks.refetch).toHaveBeenCalledOnce();
  });

  it('allows creating a leave policy with zero carryover and zero notice days', async () => {
    mocks.useListLeaveTypes.mockReturnValue({
      data: [],
      isLoading: false,
      isError: false,
      isFetching: false,
      refetch: mocks.refetch,
    });

    await renderPage();

    fireEvent.change(screen.getByLabelText(hrCommon.name), { target: { value: 'Sick Leave' } });
    fireEvent.change(screen.getByLabelText(hrLeave.policies.annualAllowance), {
      target: { value: '10' },
    });
    fireEvent.change(screen.getByLabelText(hrLeave.policies.maxCarryover), {
      target: { value: '0' },
    });
    fireEvent.change(screen.getByLabelText(hrLeave.policies.minNotice), {
      target: { value: '0' },
    });
    fireEvent.click(screen.getByRole('button', { name: hrLeave.policies.createButton }));

    expect(mocks.createMutate).toHaveBeenCalledWith(
      {
        name: 'Sick Leave',
        isPaid: true,
        requiresApproval: true,
        accrualRule: 'annual',
        accrualAmount: 10,
        maxCarryoverDays: 0,
        minNoticeDays: 0,
      },
      expect.any(Object)
    );
  });
});
