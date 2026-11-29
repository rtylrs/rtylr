import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { taskV2 } from '../../shared/lib/clients';

export type FollowState = { following: boolean; followers: number };

export const taskFollowKey = (taskId: string) => ['flow-task-follow', taskId] as const;

const toState = (res: { following?: boolean; followers?: number }): FollowState => ({
  following: Boolean(res.following),
  followers: typeof res.followers === 'number' ? res.followers : 0,
});

/** Whether the caller follows the task, and how many people do. */
export const useTaskFollow = (taskId: string | undefined) =>
  useQuery({
    queryKey: taskFollowKey(taskId ?? ''),
    enabled: Boolean(taskId),
    queryFn: async () => toState(await taskV2.getTaskFollow({ taskId: taskId ?? '' })),
    staleTime: 30_000,
  });

export const useSetTaskFollow = (taskId: string) => {
  const qc = useQueryClient();
  return useMutation<FollowState, Error, boolean, { prev?: FollowState }>({
    mutationFn: async (following) => toState(await taskV2.setTaskFollow({ taskId, following })),
    onMutate: async (following) => {
      await qc.cancelQueries({ queryKey: taskFollowKey(taskId) });
      const prev = qc.getQueryData<FollowState>(taskFollowKey(taskId));
      if (prev) {
        qc.setQueryData<FollowState>(taskFollowKey(taskId), {
          following,
          followers: Math.max(
            0,
            prev.followers + (following === prev.following ? 0 : following ? 1 : -1)
          ),
        });
      }
      return { prev };
    },
    onSuccess: (state) => qc.setQueryData(taskFollowKey(taskId), state),
    onError: (_err, _vars, ctx) => {
      if (ctx?.prev) qc.setQueryData(taskFollowKey(taskId), ctx.prev);
    },
  });
};

export type MentionGroup = { name: string; people: number };

/** Groups a comment on the task can @mention, and how many people each reaches. */
export const useMentionGroups = (taskId: string | undefined) =>
  useQuery({
    queryKey: ['flow-mention-groups', taskId ?? ''] as const,
    enabled: Boolean(taskId),
    queryFn: async (): Promise<MentionGroup[]> => {
      const res = await taskV2.listMentionGroups({ taskId: taskId ?? '' });
      return (res.groups ?? []).map((g) => ({ name: g.name ?? '', people: g.people ?? 0 }));
    },
    staleTime: 5 * 60_000,
    retry: false,
  });
