import {
  useInfiniteQuery,
  useQuery,
  type InfiniteData,
  type UseInfiniteQueryResult,
} from '@tanstack/react-query';
import type { HistoryPage } from '@voxire/utils/pos-history';
import { terminalClient } from '../../../shared/lib/clients';
import type { HistoryRequest } from './filters';
import { fetchHistoryPage } from './historyPages';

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
    // Reading again on focus would move the lines under the reader.
    refetchOnWindowFocus: false,
  });

const NO_NAMES: ReadonlyMap<string, string> = new Map();

/** Register names by id. Reading them needs its own permission: without it lines show numbers. */
export function useRegisterNames(reader: string): ReadonlyMap<string, string> {
  const { data } = useQuery({
    queryKey: ['till-history', reader, 'registers'],
    retry: false,
    queryFn: async (): Promise<ReadonlyMap<string, string>> =>
      new Map(
        ((await terminalClient.listTerminals({})).terminals ?? []).flatMap(({ id, name }) =>
          id && name?.trim() ? [[id, name.trim()] as const] : []
        )
      ),
  });
  return data ?? NO_NAMES;
}
