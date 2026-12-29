import { describe, expect, it } from 'vitest';
import type { Notification } from '../schemas/notifications';
import { buildSections, initialsOf, kindOf } from './present';
import { friendlyTime } from './time';

const n = (overrides: Partial<Notification>): Notification => ({
  id: '1',
  read: false,
  type: 'info',
  title: 'T',
  body: '',
  app: 'flow',
  createdAt: '2026-11-29T10:00:00Z',
  eventType: '',
  actorId: undefined,
  subjectId: undefined,
  actorName: '',
  subjectType: '',
  subjectTitle: '',
  contextLabel: '',
  contextColor: '',
  needsAction: false,
  done: false,
  ...overrides,
});

describe('buildSections', () => {
  it('keeps open needs-action rows apart and lets handled ones fall to updates', () => {
    const { needsYou, updates } = buildSections([
      n({ id: 'a', needsAction: true }),
      n({ id: 'b', needsAction: true, done: true }),
      n({ id: 'c' }),
    ]);
    expect(needsYou.map((x) => x.id)).toEqual(['a']);
    expect(updates.map((r) => r.notification.id)).toEqual(['b', 'c']);
  });

  it('folds updates about the same record into the newest, and keeps it unread if any is', () => {
    const { updates } = buildSections([
      n({ id: 'new', subjectType: 'task', subjectId: '9', read: true }),
      n({ id: 'other', subjectType: 'task', subjectId: '8' }),
      n({ id: 'old', subjectType: 'task', subjectId: '9', read: false }),
    ]);
    expect(updates).toHaveLength(2);
    expect(updates[0].notification.id).toBe('new');
    expect(updates[0].folded.map((x) => x.id)).toEqual(['old']);
    expect(updates[0].unread).toBe(true);
  });

  it('never folds rows without a subject, or the same id from two apps', () => {
    const { updates } = buildSections([
      n({ id: '1' }),
      n({ id: '2' }),
      n({ id: '3', app: 'flow', subjectType: 'task', subjectId: '5' }),
      n({ id: '4', app: 'crm', subjectType: 'task', subjectId: '5' }),
    ]);
    expect(updates).toHaveLength(4);
  });
});

describe('kindOf and initialsOf', () => {
  it('reads the kind from the event type and falls back to other', () => {
    expect(kindOf({ eventType: 'flow.task.mentioned' })).toBe('mentioned');
    expect(kindOf({ eventType: '' })).toBe('other');
    expect(kindOf({ eventType: 'finance.invoice.paid' })).toBe('other');
  });

  it('takes the first and last word', () => {
    expect(initialsOf('Rana Haddad')).toBe('RH');
    expect(initialsOf('  karim ')).toBe('K');
    expect(initialsOf('Anna Maria Lopez')).toBe('AL');
    expect(initialsOf('')).toBe('');
  });
});

describe('friendlyTime', () => {
  const t = (key: string, opts?: Record<string, unknown>) =>
    key.endsWith('justNow') ? 'Just now' : `${key.split('.').pop()} ${String(opts?.time ?? '')}`;
  const now = new Date('2026-11-29T15:00:00');

  it('says minutes, then today, yesterday and a short date', () => {
    expect(friendlyTime(new Date('2026-11-29T14:59:40').toISOString(), 'en', t, now)).toBe(
      'Just now'
    );
    expect(friendlyTime(new Date('2026-11-29T14:55:00').toISOString(), 'en', t, now)).toBe(
      '5 minutes ago'
    );
    expect(friendlyTime(new Date('2026-11-29T08:00:00').toISOString(), 'en', t, now)).toMatch(
      /^todayAt 8:00/
    );
    expect(friendlyTime(new Date('2026-11-28T16:30:00').toISOString(), 'en', t, now)).toMatch(
      /^yesterdayAt 4:30/
    );
    expect(friendlyTime(new Date('2026-11-23T09:00:00').toISOString(), 'en', t, now)).toMatch(
      /Nov/
    );
    expect(friendlyTime(new Date('2025-11-23T09:00:00').toISOString(), 'en', t, now)).toMatch(
      /2025/
    );
  });

  it('keeps Western digits in Arabic and survives a bad date', () => {
    expect(friendlyTime(new Date('2026-11-29T14:48:00').toISOString(), 'ar', t, now)).toMatch(/12/);
    expect(friendlyTime('not a date', 'en', t, now)).toBe('');
  });
});
