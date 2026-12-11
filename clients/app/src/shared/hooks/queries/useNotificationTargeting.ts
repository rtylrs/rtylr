import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { notificationClient } from '../../lib/clients';

// Who hears about what beyond the events themselves: per-project levels,
// keywords and important people. Following a task lives with Flow, which
// checks the task can be seen.

export type Level = 'all' | 'default' | 'mentions' | 'mute';

export const LEVELS: Level[] = ['all', 'default', 'mentions', 'mute'];

export type ScopeLevel = { app: string; scopeType: string; scopeId: string; level: Level };

export const LEVELS_KEY = ['notification-levels'] as const;
export const KEYWORDS_KEY = ['notification-keywords'] as const;
export const IMPORTANT_KEY = ['notification-important-people'] as const;

export const MAX_KEYWORDS = 20;
export const MAX_IMPORTANT = 20;

const asLevel = (value: string | undefined): Level =>
  value === 'all' || value === 'mentions' || value === 'mute' ? value : 'default';

/** The caller's levels in this workspace; anything not listed is Default. */
export const useNotificationLevels = () =>
  useQuery({
    queryKey: LEVELS_KEY,
    queryFn: async (): Promise<ScopeLevel[]> => {
      const res = await notificationClient.listNotificationLevels({});
      return (res.levels ?? []).map((l) => ({
        app: l.app ?? '',
        scopeType: l.scopeType ?? '',
        scopeId: String(l.scopeId ?? ''),
        level: asLevel(l.level),
      }));
    },
    staleTime: 60_000,
  });

/** One project's level for the caller. */
export const useProjectLevel = (projectId: string | undefined, app = 'flow'): Level => {
  const { data } = useNotificationLevels();
  if (!projectId) return 'default';
  return (
    data?.find((l) => l.app === app && l.scopeType === 'project' && l.scopeId === projectId)
      ?.level ?? 'default'
  );
};

export const useSetNotificationLevel = () => {
  const qc = useQueryClient();
  return useMutation<unknown, Error, ScopeLevel, { prev?: ScopeLevel[] }>({
    mutationFn: (l) =>
      notificationClient.setNotificationLevel({
        app: l.app,
        scopeType: l.scopeType,
        scopeId: l.scopeId,
        level: l.level,
      }),
    onMutate: async (next) => {
      await qc.cancelQueries({ queryKey: LEVELS_KEY });
      const prev = qc.getQueryData<ScopeLevel[]>(LEVELS_KEY);
      const same = (l: ScopeLevel) =>
        l.app === next.app && l.scopeType === next.scopeType && l.scopeId === next.scopeId;
      const rest = (prev ?? []).filter((l) => !same(l));
      qc.setQueryData<ScopeLevel[]>(LEVELS_KEY, next.level === 'default' ? rest : [...rest, next]);
      return { prev };
    },
    onError: (_err, _vars, ctx) => {
      if (ctx?.prev) qc.setQueryData(LEVELS_KEY, ctx.prev);
    },
    onSettled: () => void qc.invalidateQueries({ queryKey: LEVELS_KEY }),
  });
};

export const useNotificationKeywords = () =>
  useQuery({
    queryKey: KEYWORDS_KEY,
    queryFn: async () => (await notificationClient.getNotificationKeywords({})).keywords ?? [],
  });

export const useSetNotificationKeywords = () => {
  const qc = useQueryClient();
  return useMutation<string[], Error, string[], { prev?: string[] }>({
    mutationFn: async (keywords) =>
      (await notificationClient.setNotificationKeywords({ keywords })).keywords ?? [],
    onMutate: async (keywords) => {
      await qc.cancelQueries({ queryKey: KEYWORDS_KEY });
      const prev = qc.getQueryData<string[]>(KEYWORDS_KEY);
      qc.setQueryData(KEYWORDS_KEY, keywords);
      return { prev };
    },
    onSuccess: (saved) => qc.setQueryData(KEYWORDS_KEY, saved),
    onError: (_err, _vars, ctx) => {
      if (ctx?.prev) qc.setQueryData(KEYWORDS_KEY, ctx.prev);
    },
  });
};

export type Person = { id: string; name: string };
export type ImportantPeople = { chosen: string[]; people: Person[] };

const parseImportant = (res: {
  userIds?: string[];
  people?: { userId?: string; name?: string }[];
}): ImportantPeople => ({
  chosen: (res.userIds ?? []).map(String),
  people: (res.people ?? []).map((p) => ({ id: String(p.userId ?? ''), name: p.name ?? '' })),
});

export const useImportantPeople = () =>
  useQuery({
    queryKey: IMPORTANT_KEY,
    queryFn: async () => parseImportant(await notificationClient.getImportantPeople({})),
  });

export const useSetImportantPeople = () => {
  const qc = useQueryClient();
  return useMutation<ImportantPeople, Error, string[], { prev?: ImportantPeople }>({
    mutationFn: async (userIds) =>
      parseImportant(await notificationClient.setImportantPeople({ userIds })),
    onMutate: async (userIds) => {
      await qc.cancelQueries({ queryKey: IMPORTANT_KEY });
      const prev = qc.getQueryData<ImportantPeople>(IMPORTANT_KEY);
      if (prev) qc.setQueryData<ImportantPeople>(IMPORTANT_KEY, { ...prev, chosen: userIds });
      return { prev };
    },
    onSuccess: (saved) => qc.setQueryData(IMPORTANT_KEY, saved),
    onError: (_err, _vars, ctx) => {
      if (ctx?.prev) qc.setQueryData(IMPORTANT_KEY, ctx.prev);
    },
  });
};
