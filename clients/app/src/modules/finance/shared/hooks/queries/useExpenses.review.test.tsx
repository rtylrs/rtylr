// @vitest-environment happy-dom
import React from 'react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { act, renderHook } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiError } from '@voxire/voxie/finance/expenses/v1/client';
import { initTestI18n } from '../../testing/i18n';

const mocks = vi.hoisted(() => ({
  client: { updateExpenseStatus: vi.fn() },
  toast: { success: vi.fn(), error: vi.fn() },
}));

vi.mock('@voxire/api', () => ({
  createOneKitClient: () => mocks.client,
  getOneKitErrorMessage: (error: unknown, fallback: string) =>
    error instanceof Error ? error.message : fallback,
}));
vi.mock('sonner', () => ({ toast: mocks.toast }));

import { useApproveExpense, useRejectExpense } from './useExpenses';

const wrapper = ({ children }: { children: React.ReactNode }) => (
  <QueryClientProvider
    client={new QueryClient({ defaultOptions: { mutations: { retry: false } } })}
  >
    {children}
  </QueryClientProvider>
);

const refuseWith = (message: string, code?: string) =>
  mocks.client.updateExpenseStatus.mockRejectedValue(
    new ApiError(409, JSON.stringify({ message, code }))
  );

async function refusal(useReview: typeof useApproveExpense): Promise<string> {
  const { result } = renderHook(() => useReview(), { wrapper });
  await act(async () => {
    await result.current.mutateAsync('7').catch(() => undefined);
  });
  return mocks.toast.error.mock.calls[0]?.[0] as string;
}

describe('a refused expense review', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it.each([
    ['en', 'This expense has no exchange rate yet'],
    ['fr', 'Cette dépense n’a pas encore de taux de change'],
    ['ar', 'لا يوجد سعر صرف لهذا المصروف بعد'],
  ])('says in %s that the expense has no value yet', async (lang, text) => {
    await initTestI18n(lang);
    refuseWith('server text', 'expense_not_valued');
    expect(await refusal(useApproveExpense)).toContain(text);
  });

  it.each([
    ['en', 'An expense from the Register cannot be rejected yet'],
    ['fr', 'Une dépense de la caisse ne peut pas encore être refusée'],
    ['ar', 'لا يمكن رفض مصروف مسجّل من الصندوق بعد'],
  ])('says in %s that a till expense cannot be rejected yet', async (lang, text) => {
    await initTestI18n(lang);
    refuseWith('server text', 'register_expense_not_rejectable');
    expect(await refusal(useRejectExpense)).toContain(text);
  });

  it('shows the server message for a refusal it does not know', async () => {
    await initTestI18n('en');
    refuseWith('Expense review status transitions are one-way');
    expect(await refusal(useApproveExpense)).toBe('Expense review status transitions are one-way');
  });
});
