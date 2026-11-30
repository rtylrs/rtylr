import fs from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';

import { rawNavItems, menuNavItems, settingsNavItems, routeKeys } from '../shell/navigation';
import { CHANNELS, NOTIFICATION_APPS, eventKey } from '../shared/notifications/settings/catalog';
import { PAUSE_PRESETS, SNOOZE_PRESETS } from '../shared/notifications/when';
import { SHORTCUTS, VIEWS } from '../features/notifications/views';
import { KINDS } from '../shared/notifications/present';

/**
 * Keys that are built rather than written, and are therefore invisible to
 * `i18n-key-resolution.test.ts`.
 *
 * That guard collects literal `t('a.b')` keys. It cannot see `t(`nav.${key}`)`,
 * and dash has ten such call sites. This is not a per-app copy of it: it covers
 * the case that one structurally cannot.
 *
 * It is written because that blind spot already cost something. `nav.createItem`
 * and `nav.createBanner` existed in no locale, and both screens rendered English
 * to every reader, because the call site was `t(`nav.${key}`)` with an English
 * fallback beside it (rtylr#1266).
 */
const LOCALES = path.resolve(__dirname);
const LANGS = ['en', 'ar', 'fr'] as const;

function load(lang: string): Record<string, unknown> {
  const dir = path.join(LOCALES, lang);
  const tree: Record<string, unknown> = {};
  for (const file of fs.readdirSync(dir)) {
    tree[file.replace('.json', '')] = JSON.parse(fs.readFileSync(path.join(dir, file), 'utf8'));
  }
  return tree;
}

function resolves(tree: Record<string, unknown>, dotted: string): boolean {
  let node: unknown = tree;
  for (const part of dotted.split('.')) {
    if (typeof node !== 'object' || node === null) return false;
    node = (node as Record<string, unknown>)[part];
  }
  return typeof node === 'string';
}

/** Each family: the keys it can produce, derived from the code that produces them. */
const FAMILIES: Record<string, string[]> = {
  // DefaultLayout and Breadcrumbs: t(`common.nav.${key}`)
  nav: [
    ...rawNavItems.map((i) => i.key),
    ...menuNavItems.map((i) => i.key),
    ...settingsNavItems.map((i) => i.key),
    ...Object.values(routeKeys),
  ]
    // 'chat' short-circuits to the Caret header before it reaches t().
    .filter((k) => k !== 'chat')
    .map((k) => `common.nav.${k}`),

  // InviteUser and MemberDetail: t(`common.roleLabels.${roleId}`) and its
  // description twin. menu_manager is added when the menu add-on is enabled.
  roleLabels: ['admin', 'manager', 'member', 'viewer', 'menu_manager'].map(
    (r) => `common.roleLabels.${r}`
  ),
  roleDescriptions: ['admin', 'manager', 'member', 'viewer', 'menu_manager'].map(
    (r) => `common.roleDescriptions.${r}`
  ),

  // Design: t(`design.pages.${key}`)
  designPages: ['about', 'gallery', 'reviews', 'offers'].map((p) => `design.pages.${p}`),

  // PreferenceGrid: one row per catalogue event and one column per channel.
  notificationEvents: NOTIFICATION_APPS.flatMap((app) => app.events).flatMap((e) => [
    `notifications.settings.events.${eventKey(e)}.label`,
    `notifications.settings.events.${eventKey(e)}.description`,
  ]),
  notificationChannels: CHANNELS.map((c) => `notifications.settings.channels.${c}`),
  // NotificationRow: t(`notifications.sentence.${kind}`), with lead and deal
  // assignments and the no-actor and cleared-date variants.
  notificationSentences: [
    ...KINDS,
    'assignedNoActor',
    'due_cleared',
    'lead_assigned',
    'deal_assigned',
  ].map((k) => `notifications.sentence.${k}`),
  notificationApps: NOTIFICATION_APPS.map((a) => `appNames.short.${a.app}`),

  // Notification settings: quiet-hours days, scope tabs and email modes.
  notificationDays: ['sun', 'mon', 'tue', 'wed', 'thu', 'fri', 'sat'].flatMap((d) => [
    `notifications.settings.days.${d}`,
    `notifications.settings.days.${d}Short`,
  ]),
  notificationScopes: ['me', 'workspace'].map((s) => `notifications.settings.scopes.${s}`),
  notificationEmailModes: ['instant', 'digest'].map((m) => `notifications.settings.email.${m}`),

  // NotificationRow: t(`notifications.mute.${subjectType}`), with other as fallback.
  notificationMute: ['task', 'other'].map((k) => `notifications.mute.${k}`),

  // Snooze and pause menus: t(`notifications.time.snooze.${key}`) and pause twin.
  notificationSnooze: SNOOZE_PRESETS.map((k) => `notifications.time.snooze.${k}`),
  notificationPause: PAUSE_PRESETS.map((k) => `notifications.time.pause.${k}`),

  // The notifications page: filter tabs, shortcut help, and the empty state
  // for the two kind filters it offers.
  notificationFilters: VIEWS.map((v) => `notifications.filters.${v}`),
  notificationShortcuts: SHORTCUTS.map((s) => `notifications.keys.${s.label}`),
  notificationEmptyKinds: VIEWS.filter((v) => v === 'mentioned' || v === 'assigned').map(
    (v) => `notifications.empty.kind.${v}`
  ),
};

describe.each(LANGS)('dash dynamic i18n keys resolve in %s', (lang) => {
  const tree = load(lang);

  it.each(Object.entries(FAMILIES))('%s', (_family, keys) => {
    expect(keys.length).toBeGreaterThan(0);
    expect(keys.filter((k) => !resolves(tree, k))).toEqual([]);
  });
});
