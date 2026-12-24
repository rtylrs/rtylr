import React from 'react';
import path from 'node:path';
import { act, renderHook } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { errAsync } from 'neverthrow';
import type { ApiError } from '@voxire/api';
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { initTestI18nFrom } from '../../../../../test/i18nTestInstance';

const mocks = vi.hoisted(() => ({
  startBreak: vi.fn(),
  endBreak: vi.fn(),
  toastError: vi.fn(),
}));

vi.mock('../services/hrExtras', () => ({
  hrExtras: { startBreak: mocks.startBreak, endBreak: mocks.endBreak },
}));

vi.mock('sonner', () => ({
  toast: { error: mocks.toastError, success: vi.fn() },
}));

import { useEndBreak, useStartBreak } from './useHrExtras';

/** The error the HR transport hands back when the API answers with a status. */
function refusal(status: number, body: Record<string, string>): ApiError {
  return {
    status,
    code: status === 403 ? 'FORBIDDEN' : status === 409 ? 'CONFLICT' : 'SERVER_ERROR',
    message: body.message ?? '',
    cause: { isAxiosError: true, response: { status, data: body } },
  };
}

function wrapper({ children }: { children: React.ReactNode }): React.ReactElement {
  const client = new QueryClient({ defaultOptions: { mutations: { retry: false } } });
  return <QueryClientProvider client={client}>{children}</QueryClientProvider>;
}

async function startRefusedWith(error: ApiError): Promise<unknown> {
  mocks.startBreak.mockReturnValue(errAsync(error));
  const { result } = renderHook(() => useStartBreak(), { wrapper });
  await act(async () => {
    await result.current.mutateAsync({ type: 'Lunch' }).catch(() => undefined);
  });
  return mocks.toastError.mock.calls.at(-1)?.[0];
}

beforeAll(async () => {
  await initTestI18nFrom(path.resolve(import.meta.dirname, '../../locales'), 'en');
});

beforeEach(() => {
  mocks.startBreak.mockReset();
  mocks.endBreak.mockReset();
  mocks.toastError.mockReset();
});

describe('break refusals', () => {
  it('asks the person to clock in first', async () => {
    expect(
      await startRefusedWith(
        refusal(409, { code: 'not_clocked_in', message: 'Clock in before starting a break' })
      )
    ).toBe('Clock in before starting a break.');
  });

  it('explains a missing employee profile', async () => {
    expect(
      await startRefusedWith(
        refusal(409, {
          code: 'no_employee_profile',
          message: 'Starting a break needs an employee profile in HR',
        })
      )
    ).toBe('Your account has no employee profile in HR. Ask an HR manager to add you.');
  });

  it('says a break is already running', async () => {
    expect(
      await startRefusedWith(
        refusal(409, { code: 'break_in_progress', message: 'Break is already in progress' })
      )
    ).toBe('A break is already in progress. End it before starting another.');
  });

  it('names a permission refusal', async () => {
    expect(
      await startRefusedWith(
        refusal(403, { message: "You don't have permission to access this resource" })
      )
    ).toBe('You do not have permission to manage this break.');
  });

  it('keeps the general message for a server failure', async () => {
    expect(await startRefusedWith(refusal(500, { message: 'Failed to start break' }))).toBe(
      'Failed to start break'
    );
  });

  it('says a break has already ended', async () => {
    mocks.endBreak.mockReturnValue(
      errAsync(refusal(409, { code: 'break_already_ended', message: 'Break has already ended' }))
    );
    const { result } = renderHook(() => useEndBreak(), { wrapper });
    await act(async () => {
      await result.current.mutateAsync(7).catch(() => undefined);
    });
    expect(mocks.toastError).toHaveBeenCalledWith('This break has already ended.');
  });
});
