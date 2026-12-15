import {
  useMutation,
  useQuery,
  useQueryClient,
  type UseMutationResult,
  type UseQueryResult,
} from '@tanstack/react-query';
import { getOneKitErrorMessage } from '@voxire/api';
import i18next from 'i18next';
import { toast } from 'sonner';
import type { ReasonList, SaveReason } from '@voxire/voxie/pos/reason/v1/types';
import { reasonClient } from '../../lib/clients';

const reasonListKey = (kind: string): readonly string[] => ['reason-lists', kind] as const;

/** The list an answer carries. An answer without one is a broken answer, not an empty list. */
function listOf(answer: { list?: ReasonList }): ReasonList {
  if (!answer.list) throw new Error('The reason list was missing from the answer');
  return answer.list;
}

/** One of the business's reason lists, as the till offers it. */
export const useReasonList = (kind: string): UseQueryResult<ReasonList> =>
  useQuery({
    queryKey: reasonListKey(kind),
    queryFn: async (): Promise<ReasonList> => listOf(await reasonClient.getReasonList({ kind })),
  });

export interface SaveReasonListInput {
  kind: string;
  baseVersion: number;
  reasons: SaveReason[];
}

/**
 * Saves a whole list as its next version. When someone else saved since the
 * list was opened, the server refuses, and the list is read again so the
 * owner starts from their changes.
 */
export const useSaveReasonList = (): UseMutationResult<
  ReasonList,
  unknown,
  SaveReasonListInput
> => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({ kind, baseVersion, reasons }): Promise<ReasonList> =>
      listOf(await reasonClient.saveReasonList({ kind, body: { baseVersion, reasons } })),
    onSuccess: (list, { kind }): void => {
      queryClient.setQueryData(reasonListKey(kind), list);
      toast.success(i18next.t('settings.reasons.saved'));
    },
    onError: (error, { kind }): void => {
      toast.error(getOneKitErrorMessage(error, i18next.t('settings.reasons.saveFailed')));
      void queryClient.invalidateQueries({ queryKey: reasonListKey(kind) });
    },
  });
};
