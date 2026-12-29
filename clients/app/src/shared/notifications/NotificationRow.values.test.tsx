import path from 'node:path';
import React from 'react';
import { render, screen } from '@testing-library/react';
import { describe, it, expect, vi, beforeAll } from 'vitest';
import { initTestI18nFrom } from '../../../test/i18nTestInstance';
import type { Notification } from '../schemas/notifications';
import { NotificationRow, amountOf } from './NotificationRow';

const base: Notification = {
  contextLabel: '',
  contextColor: '',
  id: '10',
  read: false,
  type: 'info',
  title: 'Moved',
  body: 'done',
  app: 'flow',
  createdAt: '2026-03-11T08:30:00Z',
  eventType: 'flow.task.status_changed',
  actorId: '7',
  actorName: 'Rana Haddad',
  subjectType: 'task',
  subjectId: '41',
  subjectTitle: 'Order winter stock',
  needsAction: false,
  done: false,
};

function sentenceOf(patch: Partial<Notification>): string {
  const { unmount } = render(
    <NotificationRow
      notification={{ ...base, ...patch }}
      waiting={false}
      unread
      touch
      onOpen={vi.fn()}
      onDone={vi.fn()}
      onMarkRead={vi.fn()}
    />
  );
  const text = screen.getByRole('listitem').querySelector('button')?.textContent ?? '';
  unmount();
  return text;
}

beforeAll(() => initTestI18nFrom(path.resolve(import.meta.dirname, '../../locales'), 'en'));

describe('the status in a notification sentence', () => {
  it('names a known status in the reader’s language', () => {
    expect(sentenceOf({ body: 'in_review' })).toBe(
      'Rana Haddad moved Order winter stock to In review'
    );
  });

  // None of these is one of the six statuses.
  it.each(['done.extra', 'backlog:todo', '', 'Waiting on supplier'])(
    'shows the status "%s" as it came',
    (body) => {
      expect(sentenceOf({ body })).toBe(`Rana Haddad moved Order winter stock to ${body}`);
    }
  );

  it('does not read a status that looks like a translation call as one', () => {
    expect(sentenceOf({ body: '$t(notifications.undo)' })).toBe(
      'Rana Haddad moved Order winter stock to $t(notifications.undo)'
    );
  });
});

describe('an amount with a very long fraction', () => {
  const long = `1.${'0'.repeat(150)}5`;

  it('is still written, with a currency the formatter knows', () => {
    expect(() => amountOf(`${long} USD`, 'en')).not.toThrow();
    expect(amountOf(`${long} USD`, 'en')).toMatch(/^\$1\.0+$/);
  });

  it('is still written, with a currency the formatter refuses', () => {
    expect(() => amountOf(`${long} not-a-currency`, 'en')).not.toThrow();
    expect(amountOf(`${long} not-a-currency`, 'en')).toMatch(/^1\.0+ not-a-currency$/);
  });

  it('keeps the decimals of an ordinary amount', () => {
    expect(amountOf('5.001 KWD', 'en')).toContain('5.001');
    expect(amountOf('1250.5 USD', 'en')).toBe('$1,250.50');
  });
});
