import { describe, expect, it } from 'vitest';
import type { Ticket } from '@voxire/voxie/pager/v1/types';
import { notAnswering, phoneReach } from './phoneReach';

const NOW = '2026-12-01T12:00:00.000Z';
const ago = (seconds: number): string => new Date(Date.parse(NOW) - seconds * 1000).toISOString();

describe('phoneReach', () => {
  it('reads a page polled recently as open, even with push on', () => {
    expect(phoneReach({ phoneSeenAt: ago(30), pushOn: true }, NOW)).toBe('page');
  });

  it('falls back to push once the page has gone quiet', () => {
    expect(phoneReach({ phoneSeenAt: ago(90), pushOn: true }, NOW)).toBe('push');
  });

  it('reports no way to reach a phone with neither', () => {
    expect(phoneReach({ phoneSeenAt: ago(90) }, NOW)).toBe('none');
    expect(phoneReach({}, NOW)).toBe('none');
    expect(phoneReach({ phoneSeenAt: ago(5) }, undefined)).toBe('none');
  });
});

describe('notAnswering', () => {
  const ready = (fields: Ticket): Ticket => ({ status: 'ready', ...fields });

  it('flags a ready order unanswered for a minute', () => {
    expect(notAnswering(ready({ readyAt: ago(60) }), NOW)).toBe(true);
    expect(notAnswering(ready({ readyAt: ago(59) }), NOW)).toBe(false);
  });

  it('counts from the last call again', () => {
    expect(notAnswering(ready({ readyAt: ago(300), remindedAt: ago(10) }), NOW)).toBe(false);
  });

  it('never flags an answered or waiting order', () => {
    expect(notAnswering(ready({ readyAt: ago(300), acknowledgedAt: ago(200) }), NOW)).toBe(false);
    expect(notAnswering({ status: 'waiting', readyAt: ago(300) }, NOW)).toBe(false);
  });
});
