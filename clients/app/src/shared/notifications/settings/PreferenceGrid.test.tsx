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
