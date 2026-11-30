import path from 'node:path';
import React from 'react';
import { render, screen, within } from '@testing-library/react';
import { describe, it, expect, vi, beforeAll } from 'vitest';
import { initTestI18nFrom } from '../../../test/i18nTestInstance';
import type { Notification } from '../schemas/notifications';

vi.mock('@tanstack/react-router', () => ({ useNavigate: () => vi.fn() }));

const base: Notification = {
  id: '10',
  read: false,
  type: 'info',
  title: 'Assigned to you',
  body: '',
  app: 'flow',
  createdAt: new Date(Date.now() - 5 * 60_000).toISOString(),
  eventType: 'flow.task.assigned',
  actorId: '7',
  actorName: 'رنا حداد',
  subjectType: 'task',
  subjectId: '41',
  subjectTitle: 'Order winter stock',
  contextLabel: 'Storefront',
  contextColor: '#0e4d3b',
  needsAction: true,
  done: false,
};

const pages = vi.hoisted(() => ({ list: [] as Notification[] }));

vi.mock('../../modules/flow/shared/lib/clients', () => ({ taskV2: { addComment: vi.fn() } }));
const snoozeMock = vi.hoisted(() => vi.fn());
const muteMock = vi.hoisted(() => vi.fn());
vi.mock('../hooks/queries/useNotificationPreferences', () => ({
  useNotificationPreferences: () => ({ data: undefined }),
  useSnoozeNotification: () => ({ mutate: snoozeMock }),
  useMuteNotification: () => ({ mutate: muteMock }),
  useUnmute: () => ({ mutate: vi.fn() }),
}));

vi.mock('../hooks/queries/useNotifications', () => ({
  useNotificationPages: () => ({
    data: { pages: [{ notifications: pages.list }] },
    isLoading: false,
    isError: false,
    refetch: vi.fn(),
    hasNextPage: false,
    fetchNextPage: vi.fn(),
    isFetchingNextPage: false,
  }),
  useMarkNotificationRead: () => ({ mutate: vi.fn() }),
  useMarkNotificationsRead: () => ({ mutate: vi.fn() }),
  useMarkNotificationDone: () => ({ mutate: vi.fn() }),
  useBulkNotifications: () => ({ mutate: vi.fn(), isPending: false }),
}));

import { NotificationList } from './NotificationList';

beforeAll(() => initTestI18nFrom(path.resolve(import.meta.dirname, '../../locales'), 'ar'));

describe('NotificationList in Arabic', () => {
  it('phrases the sentence without a gendered verb and keeps the task name intact', () => {
    pages.list = [base];
    render(<NotificationList />);

    const needs = screen
      .getByRole('heading', { name: /^بانتظارك/ })
      .closest('section') as HTMLElement;
    expect(
      within(needs).getByText(
        (_, el) =>
          el?.tagName === 'BUTTON' &&
          el.textContent === 'مهمة مسندة إليك من رنا حداد: Order winter stock'
      )
    ).toBeInTheDocument();
    expect(within(needs).getByRole('button', { name: 'تم' })).toBeInTheDocument();
  });

  it('writes times with Western digits', () => {
    pages.list = [base];
    render(<NotificationList />);
    expect(document.querySelector('time')?.textContent).toMatch(/5/);
    expect(document.querySelector('time')?.textContent).not.toMatch(/[٠-٩]/);
  });

  it('uses the Arabic dual for two folded updates', () => {
    const update = (id: string): Notification => ({
      ...base,
      id,
      eventType: 'flow.task.commented',
      needsAction: false,
      body: `تعليق ${id}`,
    });
    pages.list = [update('3'), update('2'), update('1')];
    render(<NotificationList />);
    expect(screen.getByText('+ تحديثان آخران')).toBeInTheDocument();
  });
  const update = (patch: Partial<Notification>): Notification => ({
    ...base,
    needsAction: false,
    ...patch,
  });
  const sentence = (text: string) =>
    screen.getByText((_, el) => el?.tagName === 'BUTTON' && el.textContent === text);

  it('does not repeat a task title that holds the keyword', () => {
    pages.list = [
      update({
        id: '31',
        eventType: 'flow.task.keyword',
        title: 'الفرن',
        subjectTitle: 'فحص الفرن',
        body: 'فحص الفرن',
      }),
    ];
    render(<NotificationList />);
    expect(screen.getAllByText('فحص الفرن')).toHaveLength(1);
  });

  it('names the keyword, the new assignee and the new due date without a gendered verb', () => {
    pages.list = [
      update({
        id: '21',
        eventType: 'flow.task.keyword',
        title: 'الإطلاق',
        body: 'موعد الإطلاق الأحد',
      }),
      update({
        id: '22',
        subjectId: '42',
        subjectTitle: 'Pack orders',
        eventType: 'flow.task.reassigned',
        body: 'كريم',
      }),
      update({
        id: '23',
        subjectId: '43',
        subjectTitle: 'Print menu',
        eventType: 'flow.task.due_changed',
        body: '2026-12-04',
      }),
      update({
        id: '24',
        subjectId: '44',
        subjectTitle: 'Clean oven',
        eventType: 'flow.task.due_changed',
        body: '',
      }),
    ];
    render(<NotificationList />);

    expect(sentence('«الإطلاق» في Order winter stock، من رنا حداد')).toBeInTheDocument();
    // The comment that used the keyword is quoted under the sentence.
    expect(screen.getByText('موعد الإطلاق الأحد')).toBeInTheDocument();
    expect(sentence('إسناد Pack orders إلى كريم من رنا حداد')).toBeInTheDocument();
    expect(sentence('تغيير موعد Print menu إلى 4 ديسمبر من رنا حداد')).toBeInTheDocument();
    expect(sentence('إزالة موعد Clean oven من رنا حداد')).toBeInTheDocument();
  });
  it('words HR, finance and CRM notices without a gendered verb', () => {
    pages.list = [
      update({
        id: '41',
        app: 'hr',
        eventType: 'hr.leave.requested',
        subjectType: 'hr_leave_request',
        subjectId: '7',
        subjectTitle: 'إجازة سنوية',
        body: '2026-12-04/2026-12-06',
        needsAction: true,
      }),
      update({
        id: '42',
        app: 'hr',
        eventType: 'hr.leave.rejected',
        subjectType: 'hr_leave_request',
        subjectId: '8',
        subjectTitle: 'إجازة سنوية',
        body: '2026-12-04/2026-12-04\nالفريق ناقص',
      }),
      update({
        id: '43',
        app: 'finance',
        eventType: 'finance.invoice.overdue',
        subjectType: 'finance_invoice',
        subjectId: '9',
        subjectTitle: 'INV-0042',
        body: '1250.5 USD',
        needsAction: true,
      }),
      update({
        id: '44',
        app: 'crm',
        eventType: 'crm.lead.assigned',
        subjectType: 'crm_lead',
        subjectId: '10',
        subjectTitle: 'Cedar Café',
        body: '',
        needsAction: true,
      }),
      update({
        id: '45',
        app: 'crm',
        eventType: 'crm.deal.stage_changed',
        subjectType: 'crm_deal',
        subjectId: '11',
        subjectTitle: 'Bakery deal',
        body: 'Proposal',
      }),
      update({
        id: '46',
        app: 'crm',
        eventType: 'crm.lead.imported',
        subjectType: 'crm_lead_import',
        subjectId: '12',
        subjectTitle: 'spring.csv',
        body: '1250',
      }),
      update({
        id: '47',
        app: 'crm',
        eventType: 'crm.lead.captured',
        subjectType: 'crm_lead',
        subjectId: '13',
        subjectTitle: 'Saida Sweets',
        body: 'rennili',
        actorId: undefined,
        actorName: '',
        needsAction: true,
      }),
    ];
    render(<NotificationList />);

    expect(sentence('طلب إجازة من رنا حداد: إجازة سنوية، 4 ديسمبر – 6 ديسمبر')).toBeInTheDocument();
    expect(sentence('رفض إجازة سنوية (4 ديسمبر) من رنا حداد')).toBeInTheDocument();
    // The reason is quoted under the sentence.
    expect(screen.getByText('الفريق ناقص')).toBeInTheDocument();
    // The amount keeps Western digits; the currency sign follows the locale.
    expect(
      screen.getByText(
        (_, el) =>
          el?.tagName === 'BUTTON' &&
          !!el.textContent?.startsWith('تأخّر سداد INV-0042، والمبلغ المستحق') &&
          el.textContent.includes('1,250.50')
      )
    ).toBeInTheDocument();
    expect(sentence('عميل محتمل مسند إليك من رنا حداد: Cedar Café')).toBeInTheDocument();
    expect(sentence('نقل Bakery deal إلى Proposal من رنا حداد')).toBeInTheDocument();
    // How many leads keeps Western digits.
    expect(
      sentence('عملاء محتملون مستوردون لك من spring.csv بواسطة رنا حداد: 1,250')
    ).toBeInTheDocument();
    expect(sentence('عميل محتمل جديد من rennili: Saida Sweets')).toBeInTheDocument();
  });
});
