import { FLAG_KEYS, type FlagKey } from '@voxire/config';
import type { Channel } from '../../hooks/queries/useNotificationPreferences';

/** The events each app sends, in the order the settings grid lists them. */
export const NOTIFICATION_APPS: {
  app: string;
  color: string;
  events: string[];
  /** Another app whose people get these too. */
  alsoFor?: string;
  /** Sent only while the business has this feature. */
  flag?: FlagKey;
}[] = [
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
  {
    app: 'hr',
    color: '#7c3aed',
    events: ['hr.leave.requested', 'hr.leave.approved', 'hr.leave.rejected'],
  },
  {
    app: 'finance',
    color: '#16a34a',
    events: ['finance.invoice.overdue', 'finance.invoice.payment_received'],
  },
  {
    app: 'crm',
    color: '#2b6cb0',
    events: [
      'crm.lead.assigned',
      'crm.lead.imported',
      'crm.lead.captured',
      'crm.deal.assigned',
      'crm.deal.stage_changed',
      'crm.lead.team_assigned',
      'crm.deal.team_assigned',
      'crm.deal.team_stage_changed',
    ],
  },
  {
    app: 'recruit',
    color: '#0d9488',
    events: ['recruit.application.received'],
  },
  {
    app: 'pos',
    color: '#0e7490',
    events: [
      'pos.history.voids_flagged',
      'pos.history.short_close_flagged',
      'pos.history.edit_flagged',
    ],
    alsoFor: 'finance',
    flag: FLAG_KEYS.APP_POS_REGISTER,
  },
];

export const CHANNELS: Channel[] = ['in_app', 'email', 'push'];

/** Channels that are saved now and start sending in a later release. */
export const SOON_CHANNELS: ReadonlySet<Channel> = new Set<Channel>(['push']);

/** The i18n key stem for an event, for example flow_task_assigned. */
export const eventKey = (eventType: string) => eventType.replace(/\./g, '_');
