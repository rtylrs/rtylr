import type { Channel } from '../../hooks/queries/useNotificationPreferences';

/** The events each app sends, in the order the settings grid lists them. */
export const NOTIFICATION_APPS: { app: string; color: string; events: string[] }[] = [
  {
    app: 'flow',
    color: '#d93d42',
    events: [
      'flow.task.assigned',
      'flow.task.mentioned',
      'flow.task.keyword',
      'flow.task.commented',
      'flow.task.status_changed',
      'flow.task.reassigned',
      'flow.task.due_changed',
      'flow.task.due_soon',
      'flow.task.unblocked',
    ],
  },
];

export const CHANNELS: Channel[] = ['in_app', 'email', 'push'];

/** Channels that are saved now and start sending in a later release. */
export const SOON_CHANNELS: ReadonlySet<Channel> = new Set<Channel>(['push']);

/** The i18n key stem for an event, for example flow_task_assigned. */
export const eventKey = (eventType: string) => eventType.replace(/\./g, '_');
