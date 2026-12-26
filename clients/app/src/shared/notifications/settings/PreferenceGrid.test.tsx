// @vitest-environment happy-dom
import path from 'node:path';
import React from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { initTestI18nFrom } from '../../../../test/i18nTestInstance';
import type { EffectiveAccess } from '@voxire/permissions';

const userState = vi.hoisted(() => ({
  effectiveAccess: undefined as EffectiveAccess | undefined,
}));

vi.mock('../../stores/userStore', () => ({
  useUserStore: (selector: (s: { user?: { effectiveAccess?: EffectiveAccess } }) => unknown) =>
    selector({ user: { effectiveAccess: userState.effectiveAccess } }),
}));

const features = vi.hoisted(() => ({ register: true }));

vi.mock('@voxire/config', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@voxire/config')>()),
  useFeatureFlag: () => features.register,
}));

vi.mock('../../hooks/queries/useNotificationPreferences', () => ({
  usePushConfig: () => ({ data: { enabled: false } }),
}));

import { PreferenceGrid } from './PreferenceGrid';
import { NotificationRow } from '../NotificationRow';

const LOCALES_DIR = path.resolve(import.meta.dirname, '../../../locales');

const recruitPrefs = [
  {
    eventType: 'recruit.application.received',
    channel: 'in_app' as const,
    enabled: true,
    source: 'default' as const,
    workspace: true,
  },
  {
    eventType: 'recruit.application.received',
    channel: 'email' as const,
    enabled: true,
    source: 'default' as const,
    workspace: true,
  },
  {
    eventType: 'recruit.application.received',
    channel: 'push' as const,
    enabled: false,
    source: 'default' as const,
    workspace: false,
  },
];

describe('Recruit notification preferences and row rendering', () => {
  beforeEach(() => {
    userState.effectiveAccess = {
      businessId: 1,
      isOwner: false,
      isAdmin: false,
      authorizationVersion: 1,
      apps: [
        {
          appId: 'recruit',
          licensed: true,
          hasAccess: true,
          permissions: ['recruit:candidates:view'],
        },
      ],
    };
  });

  it('offers separate team alerts only with business-wide CRM access', async () => {
    await initTestI18nFrom(LOCALES_DIR, 'en');
    const onChange = vi.fn();
    const eventType = 'crm.lead.team_assigned';
    const grid = () => (
      <PreferenceGrid
        apps={['crm']}
        preferences={[{ ...recruitPrefs[0], eventType, channel: 'in_app', enabled: false }]}
        onChange={onChange}
      />
    );
    const crm: EffectiveAccess['apps'][number] = {
      appId: 'crm',
      sources: ['explicit'],
      licensed: true,
      hasAccess: true,
      permissions: ['crm:customers:view', 'crm:customers:edit'],
      permissionScopes: { 'crm:customers:view': [] },
    };
    userState.effectiveAccess!.apps = [crm];
    const view = render(grid());
    expect(screen.queryByText('Team lead assignments')).toBeNull();
    userState.effectiveAccess!.apps = [
      { ...crm, permissionScopes: { ...crm.permissionScopes, 'crm:customers:edit': [] } },
    ];
    view.rerender(grid());
    expect(screen.getByText('Team deal stage changes')).toBeInTheDocument();
    fireEvent.click(screen.getAllByRole('switch', { name: /Team lead assignments/ })[0]);
    expect(onChange).toHaveBeenCalledWith({ eventType, channel: 'in_app', enabled: true });
  });

  it.each([
    ['en', 'Recruit', 'New application', 'New application for Barista: Maya Haddad'],
    [
      'fr',
      'Recrutement',
      'Nouvelle candidature',
      'Nouvelle candidature pour Barista\u00a0: Maya Haddad',
    ],
    ['ar', 'التوظيف', 'طلب توظيف جديد', 'طلب توظيف جديد لوظيفة Barista: Maya Haddad'],
  ])(
    'shows the Recruit group and renders application notifications in %s',
    async (lang, appHeading, eventLabel, expectedSentence) => {
      await initTestI18nFrom(LOCALES_DIR, lang);
      const onChange = vi.fn();

      render(<PreferenceGrid preferences={recruitPrefs} onChange={onChange} />);

      expect(screen.getByText(appHeading)).toBeInTheDocument();
      expect(screen.getByText(eventLabel)).toBeInTheDocument();

      const switches = screen.getAllByRole('switch');
      expect(switches).toHaveLength(3);
      expect(switches[0]).toHaveAttribute('aria-checked', 'true');
      expect(switches[1]).toHaveAttribute('aria-checked', 'true');
      expect(switches[2]).toHaveAttribute('aria-checked', 'false');

      fireEvent.click(switches[1]);
      expect(onChange).toHaveBeenCalledWith({
        eventType: 'recruit.application.received',
        channel: 'email',
        enabled: false,
      });

      render(
        <NotificationRow
          notification={{
            id: '99',
            app: 'recruit',
            eventType: 'recruit.application.received',
            title: 'New application for Barista: Maya Haddad',
            body: 'Maya Haddad',
            type: 'info',
            subjectType: 'recruit_submission',
            subjectId: '42',
            subjectTitle: 'Barista',
            link: '/recruit/submissions?submission=42',
            needsAction: true,
            read: false,
            done: false,
            createdAt: String(Math.floor(Date.now() / 1000)),
          }}
          waiting
          unread
          touch={false}
          onOpen={vi.fn()}
          onDone={vi.fn()}
          onMarkRead={vi.fn()}
        />
      );

      expect(
        screen.getByText((_, el) => el?.tagName === 'BUTTON' && el.textContent === expectedSentence)
      ).toBeInTheDocument();
    }
  );

  it('hides the Recruit group when the user does not have Recruit access', async () => {
    await initTestI18nFrom(LOCALES_DIR, 'en');
    userState.effectiveAccess = {
      businessId: 1,
      isOwner: false,
      isAdmin: false,
      authorizationVersion: 1,
      apps: [
        {
          appId: 'flow',
          licensed: true,
          hasAccess: true,
          permissions: ['flow:tasks:view'],
        },
      ],
    };

    render(<PreferenceGrid preferences={recruitPrefs} onChange={vi.fn()} />);

    expect(screen.queryByText('Recruit')).not.toBeInTheDocument();
    expect(screen.queryByText('New application')).not.toBeInTheDocument();
  });
});

describe('POS flag preferences and rows', () => {
  const access = (appId: 'pos' | 'finance' | 'crm'): EffectiveAccess => ({
    businessId: 1,
    isOwner: false,
    isAdmin: false,
    authorizationVersion: 1,
    apps: [{ appId, licensed: true, hasAccess: true, permissions: [] }],
  });
  const flagged = (event: string, body: string): React.JSX.Element => (
    <NotificationRow
      notification={{
        id: event,
        app: 'pos',
        eventType: `pos.history.${event}`,
        title: 'Flag',
        body,
        type: 'warning',
        actorId: '42',
        actorName: 'Rania',
        subjectType: 'pos_location',
        subjectId: '3',
        subjectTitle: 'Hamra',
        needsAction: true,
        read: false,
        done: false,
        createdAt: String(Math.floor(Date.now() / 1000)),
      }}
      waiting
      unread
      touch={false}
      onOpen={vi.fn()}
      onDone={vi.fn()}
      onMarkRead={vi.fn()}
    />
  );

  beforeEach(() => {
    features.register = true;
  });

  it.each([
    ['pos', true, 3],
    ['finance', true, 3],
    ['crm', true, 0],
    ['pos', false, 0],
  ] as const)('for %s access with the Register %s shows %i events', async (app, on, events) => {
    await initTestI18nFrom(LOCALES_DIR, 'en');
    features.register = on;
    userState.effectiveAccess = access(app);
    render(<PreferenceGrid preferences={[]} onChange={vi.fn()} />);
    const rows = screen.queryAllByRole('rowheader', {
      name: /Many voids in one shift|Short close|Entry changed after close/,
    });
    expect(rows).toHaveLength(events);
  });

  it.each([
    [
      'en',
      'Orders voided by Rania in one shift at Hamra: 4',
      'Rania closed the register at Hamra short by KWD 5.001',
      'Rania changed a Register entry at Hamra after the shift closed',
    ],
    [
      'fr',
      'Commandes annulées par Rania en une seule session à Hamra : 4',
      'Rania a clôturé la caisse à Hamra avec un manque de 5,001 KWD',
      'Rania a modifié une opération de caisse à Hamra après la clôture de la session',
    ],
    [
      'ar',
      'عدد الطلبات الملغاة في وردية واحدة في Hamra بواسطة Rania: 4',
      'إغلاق الصندوق في Hamra بنقص قدره 5.001 د.ك. بواسطة Rania',
      'تعديل من Rania على عملية صندوق في Hamra بعد إغلاق الوردية',
    ],
  ])('says who, where and how much in %s', async (language, voids, short, edit) => {
    await initTestI18nFrom(LOCALES_DIR, language);
    render(
      <>
        {flagged('voids_flagged', '4')}
        {flagged('short_close_flagged', '5.001 KWD')}
        {flagged('edit_flagged', '')}
      </>
    );
    const said = [...document.querySelectorAll('.notif-sentence')].map((row) =>
      row.textContent?.replace(/[\u200f\u202f\u00a0]/g, (mark) => (mark === '\u200f' ? '' : ' '))
    );
    expect(said).toEqual([voids, short, edit]);
  });
});
