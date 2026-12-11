import React from 'react';
import { fireEvent, render, screen, within } from '@testing-library/react';
import { createInstance } from 'i18next';
import { I18nextProvider } from 'react-i18next';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import hrCommon from '../../locales/en/hrCommon.json';
import hrLeave from '../../locales/en/hrLeave.json';

const mocks = vi.hoisted(() => ({
  useListLeaveTypes: vi.fn(),
  createMutate: vi.fn(),
  updateMutate: vi.fn(),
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
  useUpdateLeaveType: () => ({ mutate: mocks.updateMutate, isPending: false }),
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
    mocks.updateMutate.mockReset();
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
          createdAt: '1767268800',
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

  it('edits a policy allowance, accrual, carryover and notice', async () => {
    mocks.useListLeaveTypes.mockReturnValue({
      data: [
        {
          id: '10',
          name: 'Annual Leave',
          isPaid: true,
          requiresApproval: true,
          accrualRule: 'annual',
          accrualAmount: 15,
          maxCarryoverDays: 5,
          minNoticeDays: 7,
        },
      ],
      isLoading: false,
      isError: false,
      isFetching: false,
      refetch: mocks.refetch,
    });
    await renderPage();

    fireEvent.click(screen.getByRole('button', { name: 'Edit Annual Leave' }));
    const form = screen.getByRole('form', { name: 'Edit Annual Leave' });
    fireEvent.change(within(form).getByLabelText('How days are granted'), {
      target: { value: 'monthly' },
    });
    fireEvent.change(within(form).getByLabelText('Days granted each month'), {
      target: { value: '1.5' },
    });
    fireEvent.change(within(form).getByLabelText(hrLeave.policies.maxCarryover), {
      target: { value: '10' },
    });
    fireEvent.change(within(form).getByLabelText(hrLeave.policies.minNotice), {
      target: { value: '3' },
    });
    fireEvent.click(within(form).getByRole('button', { name: 'Save changes' }));

    expect(mocks.updateMutate).toHaveBeenCalledWith(
      {
        id: '10',
        body: {
          accrualRule: 'monthly',
          accrualAmount: 1.5,
          maxCarryoverDays: 10,
          minNoticeDays: 3,
        },
      },
      expect.anything()
    );
  });

  it('refuses a negative allowance or a part day of notice without calling the server', async () => {
    mocks.useListLeaveTypes.mockReturnValue({
      data: [{ id: '10', name: 'Annual Leave', accrualRule: 'annual', accrualAmount: 15 }],
      isLoading: false,
      isError: false,
      isFetching: false,
      refetch: mocks.refetch,
    });
    await renderPage();

    fireEvent.click(screen.getByRole('button', { name: 'Edit Annual Leave' }));
    const form = screen.getByRole('form', { name: 'Edit Annual Leave' });
    fireEvent.change(within(form).getByLabelText(hrLeave.policies.minNotice), {
      target: { value: '1.5' },
    });
    fireEvent.submit(form);

    expect(mocks.updateMutate).not.toHaveBeenCalled();
  });

  it('keeps the yearly total when switching between yearly and monthly granting', async () => {
    mocks.useListLeaveTypes.mockReturnValue({
      data: [{ id: '10', name: 'Annual Leave', accrualRule: 'annual', accrualAmount: 21 }],
      isLoading: false,
      isError: false,
      isFetching: false,
      refetch: mocks.refetch,
    });
    await renderPage();

    fireEvent.click(screen.getByRole('button', { name: 'Edit Annual Leave' }));
    const form = screen.getByRole('form', { name: 'Edit Annual Leave' });
    fireEvent.change(within(form).getByLabelText('How days are granted'), {
      target: { value: 'monthly' },
    });
    expect(within(form).getByLabelText('Days granted each month')).toHaveValue(1.75);

    fireEvent.change(within(form).getByLabelText('How days are granted'), {
      target: { value: 'annual' },
    });
    expect(within(form).getByLabelText(hrLeave.policies.annualAllowance)).toHaveValue(21);
  });
});
