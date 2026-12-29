import {
  useInfiniteQuery,
  useQuery,
  type InfiniteData,
  type UseInfiniteQueryResult,
} from '@tanstack/react-query';
import type { HistoryPage } from '@voxire/utils/pos-history';
import { terminalClient } from '../../../shared/lib/clients';
import type { HistoryRequest } from './filters';
import { fetchHistoryPage, SearchTooLongError } from './historyPages';
import { shouldRetryQuery } from '../../../shared/lib/react-query';

/** History lines, newest first. `reader` keeps one person's lines from another's. */
export const useTillHistory = (
  reader: string,
  request: HistoryRequest | null
): UseInfiniteQueryResult<InfiniteData<HistoryPage>> =>
  useInfiniteQuery({
    queryKey: ['till-history', reader, request],
    enabled: request !== null,
    initialPageParam: '',
    queryFn: async ({ pageParam }): Promise<HistoryPage> => {
      if (!request) throw new Error('No History request');
      return fetchHistoryPage(request, pageParam);
    },
    getNextPageParam: (page) => page.nextCursor ?? undefined,
    // The same search would only take as long again.
    retry: (failures, error) =>
      !(error instanceof SearchTooLongError) && shouldRetryQuery(failures, error),
    // Reading again on focus would move the lines under the reader.
    refetchOnWindowFocus: false,
  });

export interface Register {
  id: string;
  /** Empty when nobody named it. */
  name: string;
  locationId: string;
}
const NO_REGISTERS: readonly Register[] = [];

/**
 * The business's registers. Reading them needs its own permission: without it
 * lines show numbers, and there is no register to choose.
 */
export function useRegisters(reader: string): readonly Register[] {
  const { data } = useQuery({
    queryKey: ['till-history', reader, 'registers'],
    retry: false,
    queryFn: async (): Promise<readonly Register[]> =>
      ((await terminalClient.listTerminals({})).terminals ?? []).flatMap(
        ({ id, name, branchId }) =>
          id ? [{ id, name: name?.trim() ?? '', locationId: branchId ?? '' }] : []
      ),
  });
  return data ?? NO_REGISTERS;
}
