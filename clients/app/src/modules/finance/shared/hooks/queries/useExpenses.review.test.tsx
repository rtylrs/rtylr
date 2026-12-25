// @vitest-environment happy-dom
import React from 'react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { act, renderHook } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiError } from '@voxire/voxie/finance/expenses/v1/client';
import { initTestI18n } from '../../testing/i18n';

const mocks = vi.hoisted(() => ({
  client: { updateExpenseStatus: vi.fn(), reviewRegisterExpense: vi.fn() },
  toast: { success: vi.fn(), error: vi.fn() },
}));

vi.mock('@voxire/api', () => ({
  createOneKitClient: () => mocks.client,
  getOneKitErrorMessage: (error: unknown, fallback: string) =>
    error instanceof Error ? error.message : fallback,
}));
vi.mock('sonner', () => ({ toast: mocks.toast }));

import { useApproveExpense, useRejectExpense, useReviewRegisterExpense } from './useExpenses';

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
    ['en', 'An expense from the Register is rejected from its own page'],
    ['fr', 'Une dépense de la caisse se refuse depuis sa propre page'],
    ['ar', 'يُرفض المصروف المسجّل من الصندوق من صفحته'],
  ])('says in %s where a till expense is rejected', async (lang, text) => {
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

describe('the review of a till expense', () => {
  beforeEach(async () => {
    vi.clearAllMocks();
    await initTestI18n('en');
    mocks.client.reviewRegisterExpense.mockResolvedValue({});
  });

  const correction = {
    categoryId: 12,
    description: 'Ice',
    vendor: 'Corner shop',
    reference: 'R-2',
    reason: 'Wrong category',
  };

  it('confirms the version the manager saw and refreshes every figure it moves', async () => {
    const queryClient = new QueryClient();
    const invalidate = vi.spyOn(queryClient, 'invalidateQueries');
    const { result } = renderHook(() => useReviewRegisterExpense(), {
      wrapper: ({ children }) => (
        <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>
      ),
    });
    await act(() => result.current.mutateAsync({ id: '7', version: 2 }));

    expect(mocks.client.reviewRegisterExpense).toHaveBeenCalledWith({
      id: '7',
      body: { action: 'confirm', reviewVersion: 2 },
    });
    expect(mocks.toast.success).toHaveBeenCalledWith('Expense confirmed');
    const keys = invalidate.mock.calls.map(([filter]) => filter?.queryKey?.join('/'));
    expect(keys).toEqual(
      expect.arrayContaining(['finance/expenses', 'finance/pl', 'finance/expense/7'])
    );
  });

  it('sends a correction with no category as none, and no rate unless one is given', async () => {
    const { result } = renderHook(() => useReviewRegisterExpense(), { wrapper });
    await act(() =>
      result.current.mutateAsync({
        id: '7',
        version: 0,
        correction: { ...correction, categoryId: null },
      })
    );
    expect(mocks.client.reviewRegisterExpense).toHaveBeenCalledWith({
      id: '7',
      body: { action: 'correct', reviewVersion: 0, ...correction, categoryId: undefined },
    });
    expect(mocks.toast.success).toHaveBeenCalledWith('Expense corrected');
  });

  it.each([
    [{ action: 'reject', reason: 'Not ours' }, 'Expense rejected'],
    [{ action: 'settle', reason: 'Returned', accountId: '31' }, 'Expense settled'],
    [{ action: 'write_off', reason: 'Gone', exchangeRate: '89500' }, 'Expense written off'],
  ] as const)(
    'sends the decision %o and refreshes the accounts it moves',
    async (decision, told) => {
      const queryClient = new QueryClient();
      const invalidate = vi.spyOn(queryClient, 'invalidateQueries');
      const { result } = renderHook(() => useReviewRegisterExpense(), {
        wrapper: ({ children }) => (
          <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>
        ),
      });
      await act(() => result.current.mutateAsync({ id: '7', version: 1, decision }));
      expect(mocks.client.reviewRegisterExpense).toHaveBeenCalledWith({
        id: '7',
        body: { ...decision, reviewVersion: 1 },
      });
      expect(mocks.toast.success).toHaveBeenCalledWith(told);
      const keys = invalidate.mock.calls.map(([filter]) => filter?.queryKey?.join('/'));
      expect(keys).toEqual(
        expect.arrayContaining(['finance/chart-of-accounts', 'finance/journal'])
      );
    }
  );

  // Each refusal is told in the reader's language, never as the server's text.
  it.each([
    'expense_not_valued',
    'expense_review_stale',
    'invalid_exchange_rate',
    'exchange_rate_not_needed',
    'expense_category_not_found',
    'nothing_to_correct',
    'register_expense_needs_review',
    'register_expense_not_deletable',
    'register_expense_rejected',
    'register_expense_not_rejected',
    'register_expense_settled',
    'register_expense_written_off',
    'register_expense_voided',
    'settle_account_invalid',
  ])('translates the refusal %s', async (code) => {
    const told = new Set<string>();
    for (const lang of ['en', 'fr', 'ar']) {
      await initTestI18n(lang);
      mocks.toast.error.mockClear();
      mocks.client.reviewRegisterExpense.mockRejectedValue(
        new ApiError(409, JSON.stringify({ message: 'server text', code }))
      );
      const { result } = renderHook(() => useReviewRegisterExpense(), { wrapper });
      await act(async () => {
        await result.current.mutateAsync({ id: '7', version: 0 }).catch(() => undefined);
      });
      const message = mocks.toast.error.mock.calls[0]?.[0] as string;
      expect(message).not.toContain('server text');
      expect(message).not.toContain('reviewRefused');
      told.add(message);
    }
    expect(told.size).toBe(3);
  });
});
