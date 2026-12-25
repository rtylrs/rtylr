import type { PropsWithChildren } from 'react';
import { beforeEach, expect, it, vi } from 'vitest';
import { act, renderHook, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';

const api = vi.hoisted(() => ({ get: vi.fn(), put: vi.fn() }));
vi.mock('../../shared/lib/clients', () => ({
  projectV2: { getProjectViewSettings: api.get, saveProjectViewSettings: api.put },
}));

import { useBoardViewSettings } from './useBoardViewSettings';

beforeEach(() => {
  api.get.mockReset();
  api.put.mockReset().mockResolvedValue({});
});

it('changes one card field and leaves the others the account holds, even unseen', async () => {
  const held = { groupBy: 'priority', cardFields: { estimate: true, labels: false } };
  api.get
    .mockRejectedValueOnce(new Error('500'))
    .mockResolvedValue({ settings: JSON.stringify(held) });
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const { result } = renderHook(() => useBoardViewSettings('2', '1'), {
    wrapper: ({ children }: PropsWithChildren) => (
      <QueryClientProvider client={client}>{children}</QueryClientProvider>
    ),
  });
  await waitFor(() => expect(result.current.ready).toBe(true));

  act(() => result.current.update({ cardFields: { cycle: true } }));
  await waitFor(() => expect(api.put).toHaveBeenCalledTimes(1));
  expect(JSON.parse(api.put.mock.calls[0][0].settings)).toMatchObject({
    groupBy: 'priority',
    cardFields: { estimate: true, labels: false, cycle: true },
  });
  await waitFor(() => expect(result.current.settings.cardFields.estimate).toBe(true));
});
