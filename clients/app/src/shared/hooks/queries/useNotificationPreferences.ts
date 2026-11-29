import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import type {
  DeliverySettings,
  EffectivePreference,
  GetPreferencesResponse,
} from '@voxire/voxie/hub/notification/v1/types';
import { notificationClient } from '../../lib/clients';
import { notificationPagesKey } from './useNotifications';

export type Channel = 'in_app' | 'email' | 'push';

export type PreferenceChoice = { eventType: string; channel: Channel; enabled: boolean };

export type Preference = {
  eventType: string;
  channel: Channel;
  enabled: boolean;
  source: 'user' | 'workspace' | 'default';
  workspaceEnabled: boolean;
};

export type Delivery = {
  emailMode: 'instant' | 'digest';
  digestTime: string;
  timezone: string;
  quietEnabled: boolean;
  quietStart: string;
  quietEnd: string;
  /** Bit 0 is Sunday through bit 6 Saturday. */
  quietDays: number;
};

export type NotificationPreferences = {
  mine: Preference[];
  workspace: Preference[];
  delivery: Delivery;
  canManageWorkspace: boolean;
  /** When email and push resume; null when they are not paused. */
  pausedUntil: Date | null;
};

export type MutedRecord = {
  app: string;
  subjectType: string;
  subjectId: string;
  subjectTitle: string;
  contextLabel: string;
};

export type SnoozedItem = {
  id: string;
  app: string;
  title: string;
  subjectTitle: string;
  contextLabel: string;
  until: string;
};

export const PREFERENCES_KEY = ['notification-preferences'] as const;
export const MUTES_KEY = ['notification-mutes'] as const;

const toPreference = (p: EffectivePreference): Preference => ({
  eventType: p.eventType ?? '',
  channel: (p.channel ?? 'in_app') as Channel,
  enabled: Boolean(p.enabled),
  source: (p.source ?? 'default') as Preference['source'],
  workspaceEnabled: Boolean(p.workspaceEnabled),
});

export const defaultTimezone = (): string => {
  try {
    return Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC';
  } catch {
    return 'UTC';
  }
};

const toDelivery = (d: DeliverySettings | undefined): Delivery => ({
  emailMode: d?.emailMode === 'digest' ? 'digest' : 'instant',
  digestTime: d?.digestTime || '08:00',
  // Nothing saved yet reads back as UTC; the browser's own zone is the better
  // starting point, and it is saved with the first change.
  timezone: d?.timezone && d.timezone !== 'UTC' ? d.timezone : defaultTimezone(),
  quietEnabled: Boolean(d?.quietEnabled),
  quietStart: d?.quietStart || '20:00',
  quietEnd: d?.quietEnd || '08:00',
  quietDays: typeof d?.quietDays === 'number' ? d.quietDays : 127,
});

export const parsePreferences = (res: GetPreferencesResponse): NotificationPreferences => ({
  mine: (res.preferences ?? []).map(toPreference),
  workspace: (res.workspace ?? []).map(toPreference),
  delivery: toDelivery(res.delivery),
  canManageWorkspace: Boolean(res.canManageWorkspace),
  pausedUntil: parsePausedUntil(res.delivery?.pausedUntil),
});

function parsePausedUntil(value: string | undefined): Date | null {
  if (!value) return null;
  const at = new Date(value);
  return Number.isNaN(at.getTime()) || at.getTime() <= Date.now() ? null : at;
}

export const useNotificationPreferences = () =>
  useQuery({
    queryKey: PREFERENCES_KEY,
    queryFn: async () => parsePreferences(await notificationClient.getPreferences({})),
  });

const applyChoices = (
  list: Preference[],
  choices: PreferenceChoice[],
  source: Preference['source']
) =>
  list.map((p) => {
    const choice = choices.find((c) => c.eventType === p.eventType && c.channel === p.channel);
    return choice ? { ...p, enabled: choice.enabled, source } : p;
  });

type Snapshot = { prev: NotificationPreferences | undefined };

/** Saves the caller's own choices and, when given, their delivery settings. */
export const useUpdateNotificationPreferences = () => {
  const qc = useQueryClient();
  return useMutation<
    unknown,
    Error,
    { choices: PreferenceChoice[]; delivery?: Delivery },
    Snapshot
  >({
    mutationFn: ({ choices, delivery }) =>
      notificationClient.updatePreferences({
        preferences: choices,
        ...(delivery ? { delivery } : {}),
      }),
    onMutate: async ({ choices, delivery }) => {
      await qc.cancelQueries({ queryKey: PREFERENCES_KEY });
      const prev = qc.getQueryData<NotificationPreferences>(PREFERENCES_KEY);
      if (prev) {
        qc.setQueryData<NotificationPreferences>(PREFERENCES_KEY, {
          ...prev,
          mine: applyChoices(prev.mine, choices, 'user'),
          delivery: delivery ?? prev.delivery,
        });
      }
      return { prev };
    },
    onError: (_err, _vars, ctx) => {
      if (ctx?.prev) qc.setQueryData(PREFERENCES_KEY, ctx.prev);
    },
    onSettled: () => void qc.invalidateQueries({ queryKey: PREFERENCES_KEY }),
  });
};

/** Saves the business's starting choices; owners and admins only. */
export const useUpdateWorkspaceDefaults = () => {
  const qc = useQueryClient();
  return useMutation<unknown, Error, PreferenceChoice[], Snapshot>({
    mutationFn: (choices) => notificationClient.updateWorkspaceDefaults({ preferences: choices }),
    onMutate: async (choices) => {
      await qc.cancelQueries({ queryKey: PREFERENCES_KEY });
      const prev = qc.getQueryData<NotificationPreferences>(PREFERENCES_KEY);
      if (prev) {
        const workspace = applyChoices(prev.workspace, choices, 'workspace').map((p) => ({
          ...p,
          workspaceEnabled: p.enabled,
        }));
        // People who made no choice of their own follow the new default.
        const mine = prev.mine.map((p) => {
          const w = workspace.find((x) => x.eventType === p.eventType && x.channel === p.channel);
          if (!w) return p;
          return p.source === 'user'
            ? { ...p, workspaceEnabled: w.enabled }
            : { ...p, enabled: w.enabled, source: w.source, workspaceEnabled: w.enabled };
        });
        qc.setQueryData<NotificationPreferences>(PREFERENCES_KEY, { ...prev, workspace, mine });
      }
      return { prev };
    },
    onError: (_err, _vars, ctx) => {
      if (ctx?.prev) qc.setQueryData(PREFERENCES_KEY, ctx.prev);
    },
    onSettled: () => void qc.invalidateQueries({ queryKey: PREFERENCES_KEY }),
  });
};

export const useResetNotificationPreferences = () => {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: () => notificationClient.resetPreferences({}),
    onSettled: () => void qc.invalidateQueries({ queryKey: PREFERENCES_KEY }),
  });
};

export const useNotificationMutes = () =>
  useQuery({
    queryKey: MUTES_KEY,
    queryFn: async () => {
      const res = await notificationClient.listMutes({});
      const mutes: MutedRecord[] = (res.mutes ?? []).map((m) => ({
        app: m.app ?? '',
        subjectType: m.subjectType ?? '',
        subjectId: m.subjectId ?? '',
        subjectTitle: m.subjectTitle ?? '',
        contextLabel: m.contextLabel ?? '',
      }));
      const snoozed: SnoozedItem[] = (res.snoozed ?? []).map((s) => ({
        id: s.id ?? '',
        app: s.app ?? '',
        title: s.title ?? '',
        subjectTitle: s.subjectTitle ?? '',
        contextLabel: s.contextLabel ?? '',
        until: s.until ?? '',
      }));
      return { mutes, snoozed };
    },
  });

const useRefreshNotifications = () => {
  const qc = useQueryClient();
  return () => {
    void qc.invalidateQueries({ queryKey: ['notifications'] });
    void qc.invalidateQueries({ queryKey: ['flow-notifications'] });
    void qc.invalidateQueries({ queryKey: MUTES_KEY });
  };
};

/** Stops notifications about the record a notification is about. */
export const useMuteNotification = () => {
  const refresh = useRefreshNotifications();
  return useMutation({
    mutationFn: (id: string) => notificationClient.muteNotification({ id }),
    onSettled: refresh,
  });
};

export const useUnmute = () => {
  const refresh = useRefreshNotifications();
  return useMutation({
    mutationFn: ({
      app,
      subjectType,
      subjectId,
    }: Pick<MutedRecord, 'app' | 'subjectType' | 'subjectId'>) =>
      notificationClient.removeMute({ app, subjectType, subjectId }),
    onSettled: refresh,
  });
};

/**
 * Hides a notification until `until`, or brings it back now when `until` is
 * null. The row leaves every cached list straight away.
 */
export const useSnoozeNotification = () => {
  const qc = useQueryClient();
  const refresh = useRefreshNotifications();
  return useMutation({
    mutationFn: ({ id, until }: { id: string; until: Date | null }) =>
      notificationClient.snoozeNotification({ id, until: until ? until.toISOString() : '' }),
    onMutate: async ({ id, until }) => {
      if (!until) return;
      await qc.cancelQueries({ queryKey: ['notifications'] });
      qc.setQueryData<{ id: string }[]>(['notifications'], (old) =>
        old?.filter((n) => n.id !== id)
      );
      qc.setQueriesData<{ pages: { notifications: { id: string }[] }[] }>(
        { queryKey: notificationPagesKey().slice(0, 2) },
        (old) =>
          old
            ? {
                ...old,
                pages: old.pages.map((page) => ({
                  ...page,
                  notifications: page.notifications.filter((n) => n.id !== id),
                })),
              }
            : old
      );
    },
    onSettled: refresh,
  });
};

export const PUSH_CONFIG_KEY = ['notification-push-config'] as const;

/** Whether this server sends pushes, and the key browsers subscribe with. */
export const usePushConfig = () =>
  useQuery({
    queryKey: PUSH_CONFIG_KEY,
    queryFn: async () => {
      const res = await notificationClient.getPushConfig({});
      return { enabled: Boolean(res.enabled), publicKey: res.publicKey ?? '' };
    },
    staleTime: 10 * 60_000,
    retry: false,
  });

/**
 * Pauses email and push until `until`, or resumes them with null. The bell
 * keeps filling either way.
 */
export const usePauseNotifications = () => {
  const qc = useQueryClient();
  return useMutation<unknown, Error, Date | null, Snapshot>({
    mutationFn: (until) =>
      notificationClient.pauseNotifications({ until: until ? until.toISOString() : '' }),
    onMutate: async (until) => {
      await qc.cancelQueries({ queryKey: PREFERENCES_KEY });
      const prev = qc.getQueryData<NotificationPreferences>(PREFERENCES_KEY);
      if (prev)
        qc.setQueryData<NotificationPreferences>(PREFERENCES_KEY, { ...prev, pausedUntil: until });
      return { prev };
    },
    onError: (_err, _vars, ctx) => {
      if (ctx?.prev) qc.setQueryData(PREFERENCES_KEY, ctx.prev);
    },
    onSettled: () => void qc.invalidateQueries({ queryKey: PREFERENCES_KEY }),
  });
};
