import path from 'node:path';
import React from 'react';
import { render, screen } from '@testing-library/react';
import { describe, it, expect, vi, beforeAll } from 'vitest';
import { initTestI18nFrom } from '../../../test/i18nTestInstance';
import type { Notification } from '../schemas/notifications';
import { NotificationRow } from './NotificationRow';

const locales = path.resolve(import.meta.dirname, '../../locales');

// A sentence with all three values: who, what, and who has it now.
const base: Notification = {
  contextLabel: '',
  contextColor: '',
  id: '10',
  read: false,
  type: 'info',
  title: 'Reassigned',
  body: 'Omar Khoury',
  app: 'flow',
  createdAt: '2026-03-11T08:30:00Z',
  eventType: 'flow.task.reassigned',
  actorId: '7',
  actorName: 'Rana Haddad',
  subjectType: 'task',
  subjectId: '41',
  subjectTitle: 'Order winter stock',
  needsAction: false,
  done: false,
};

function sentenceOf(patch: Partial<Notification> = {}): HTMLElement {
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
  const sentence = screen.getByRole('listitem').querySelector('button');
  if (!sentence) throw new Error('The row has no sentence');
  const copy = sentence.cloneNode(true) as HTMLElement;
  unmount();
  return copy;
}

const bold = (sentence: HTMLElement) =>
  [...sentence.querySelectorAll('strong')].map((element) => element.textContent);

// Text that looks like markup or like a placeholder, shown as typed.
const TYPED = [
  '<subject style="x">q</subject>',
  '<actor class="a">q</actor> <status id="s">r</status>',
  'Fix the <subject board',
  '</subject> stray close',
  '{{actor}} and {{status}} and {{subject}}',
  '<b>bold</b> <i>urgent</i> <strong>now</strong><br/>',
  'Tom & Jerry &amp; &lt;co&gt;',
  '$t(notifications.done)',
];

describe('a notification sentence in English', () => {
  beforeAll(() => initTestI18nFrom(locales, 'en'));

  it('keeps its words, their order and the bold values', () => {
    const sentence = sentenceOf();
    expect(sentence.textContent).toBe('Rana Haddad gave Order winter stock to Omar Khoury');
    expect(bold(sentence)).toEqual(['Rana Haddad', 'Order winter stock', 'Omar Khoury']);
    expect(sentence.querySelectorAll('*')).toHaveLength(3);
  });

  it.each(TYPED)('shows the title %s as typed', (text) => {
    const sentence = sentenceOf({ subjectTitle: text });
    expect(sentence.textContent).toBe(`Rana Haddad gave ${text} to Omar Khoury`);
    expect(bold(sentence)).toEqual(['Rana Haddad', text, 'Omar Khoury']);
    expect(sentence.querySelectorAll('*')).toHaveLength(3);
  });

  it.each(TYPED)('shows the name %s as typed', (text) => {
    const sentence = sentenceOf({ actorName: text });
    expect(sentence.textContent).toBe(`${text} gave Order winter stock to Omar Khoury`);
    expect(bold(sentence)).toEqual([text, 'Order winter stock', 'Omar Khoury']);
    expect(sentence.querySelectorAll('*')).toHaveLength(3);
  });

  it.each(TYPED)('shows the third value %s as typed', (text) => {
    const sentence = sentenceOf({ body: text });
    expect(sentence.textContent).toBe(`Rana Haddad gave Order winter stock to ${text}`);
    expect(bold(sentence)).toEqual(['Rana Haddad', 'Order winter stock', text]);
    expect(sentence.querySelectorAll('*')).toHaveLength(3);
  });

  it.each(TYPED)('shows a title with no sentence around it, %s, as typed', (text) => {
    const sentence = sentenceOf({ subjectTitle: undefined, title: text });
    expect(sentence.textContent).toBe(text);
    expect(sentence.querySelectorAll('*')).toHaveLength(1);
  });
});

describe('a notification sentence in Arabic', () => {
  beforeAll(() => initTestI18nFrom(locales, 'ar'));

  it('keeps its words, their order and the bold values', () => {
    const sentence = sentenceOf();
    expect(sentence.textContent).toBe('إسناد Order winter stock إلى Omar Khoury من Rana Haddad');
    expect(bold(sentence)).toEqual(['Order winter stock', 'Omar Khoury', 'Rana Haddad']);
  });

  it('shows a title that looks like a tag as typed', () => {
    const sentence = sentenceOf({ subjectTitle: TYPED[0] });
    expect(sentence.textContent).toBe(`إسناد ${TYPED[0]} إلى Omar Khoury من Rana Haddad`);
    expect(bold(sentence)).toEqual([TYPED[0], 'Omar Khoury', 'Rana Haddad']);
  });
});

describe('a notification sentence in French', () => {
  beforeAll(() => initTestI18nFrom(locales, 'fr'));

  it('keeps its words, their order and the bold values', () => {
    const sentence = sentenceOf();
    expect(sentence.textContent).toBe('Rana Haddad a confié Order winter stock à Omar Khoury');
    expect(bold(sentence)).toEqual(['Rana Haddad', 'Order winter stock', 'Omar Khoury']);
  });

  it('shows a title that looks like a tag as typed', () => {
    const sentence = sentenceOf({ subjectTitle: TYPED[0] });
    expect(sentence.textContent).toBe(`Rana Haddad a confié ${TYPED[0]} à Omar Khoury`);
    expect(bold(sentence)).toEqual(['Rana Haddad', TYPED[0], 'Omar Khoury']);
  });
});
