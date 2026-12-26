import React from 'react';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { createEffectiveAccess } from '../../../../../test/effectiveAccess';

const mocks = vi.hoisted(() => ({
  get: vi.fn(),
  add: vi.fn(),
  error: vi.fn(),
  effectiveAccess: undefined as unknown,
}));

vi.mock('../../shared/lib/clients', () => ({ hrTransport: { get: mocks.get } }));
vi.mock('@voxire/api', () => ({
  unwrap: (value: unknown) => value,
  getOneKitErrorMessage: () => '',
}));
vi.mock('../../../../shared/stores/userStore', () => ({
  useUserStore: { getState: () => ({ user: { effectiveAccess: mocks.effectiveAccess } }) },
}));
vi.mock('../../shared/hooks/useHrExtras', () => ({
  useDocuments: () => ({
    data: [
      {
        id: 5,
        staffId: 41,
        staffName: 'Alex Chen',
        name: 'Contract.pdf',
        type: 'Contract',
        uploadedAt: '2026-01-01',
        sizeKb: 0,
      },
    ],
    isLoading: false,
    refetch: vi.fn(),
  }),
  useExpiringDocuments: () => ({ data: [] }),
  useAddDocument: () => ({ mutate: mocks.add }),
  useDeleteDocument: () => ({ mutate: vi.fn() }),
}));
vi.mock('../../shared/components/DocumentUpload', () => ({
  default: ({
    onFile,
  }: {
    onFile: (file: { name: string; sizeKb: number; url: string }) => void;
  }) => (
    <button
      type="button"
      onClick={() =>
        onFile({ name: 'new.pdf', sizeKb: 3, url: 'https://files.example.invalid/new' })
      }
    >
      choose file
    </button>
  ),
}));
vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));
vi.mock('react-i18next', () => ({ useTranslation: () => ({ t: (key: string) => key }) }));
vi.mock('sonner', () => ({ toast: { success: vi.fn(), error: mocks.error } }));

import Documents from './Documents';

const open = (permissions: string[]): void => {
  mocks.effectiveAccess = createEffectiveAccess('hr', { permissions });
  render(
    <QueryClientProvider
      client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
    >
      <Documents />
    </QueryClientProvider>
  );
};

describe('Documents', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    const everyone = Array.from({ length: 101 }, (_, index) => ({
      id: String(200 + index),
      firstName: 'Person',
      lastName: String(index),
    }));
    mocks.get.mockImplementation(
      (path: string, { params }: { params: { limit: number; offset: number } }) =>
        Promise.resolve({
          employees:
            path === '/hr/employees'
              ? everyone.slice(params.offset, params.offset + params.limit)
              : [],
        })
    );
  });

  it('files an upload under the employee record, past the first page too', async () => {
    open(['hr:employees:view', 'hr:employees:manage']);
    const last = await screen.findByRole('option', { name: 'Person 100' });

    fireEvent.change(screen.getByLabelText('hrDocuments.filterEmployee'), {
      target: { value: (last as HTMLOptionElement).value },
    });
    fireEvent.click(screen.getByText('choose file'));

    await waitFor(() => expect(mocks.add).toHaveBeenCalledTimes(1));
    expect(mocks.add.mock.calls[0][0]).toMatchObject({ staffId: 300, staffName: 'Person 100' });
  });

  it('sends nothing and says why when nobody is chosen', async () => {
    open(['hr:employees:view', 'hr:employees:manage']);
    await screen.findByRole('option', { name: 'Person 0' });

    fireEvent.click(screen.getByText('choose file'));

    expect(mocks.add).not.toHaveBeenCalled();
    expect(mocks.error).toHaveBeenCalledWith('hrDocuments.selectEmployeeFirst');
  });

  it('leaves adding and removing to HR managers', () => {
    open(['hr:employees:view']);

    expect(screen.getByText('Contract.pdf')).toBeInTheDocument();
    expect(screen.queryByText('choose file')).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'hrCommon.delete' })).not.toBeInTheDocument();
    expect(mocks.get).not.toHaveBeenCalled();
  });
});
