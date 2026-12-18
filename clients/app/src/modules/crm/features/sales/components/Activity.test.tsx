import path from 'node:path';
import React from 'react';
import { render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { initTestI18nFrom } from '../../../../../../test/i18nTestInstance';

const activitiesState = vi.hoisted(() => ({
  items: [] as Array<Record<string, unknown>>,
}));

vi.mock('../data/queries', () => ({
  useActivities: () => ({
    data: { pages: [{ activities: activitiesState.items }] },
    isPending: false,
    isError: false,
    hasNextPage: false,
    isFetchingNextPage: false,
    fetchNextPage: vi.fn(),
  }),
  useDeleteActivity: () => ({ mutate: vi.fn(), isPending: false }),
  useLogActivity: () => ({ mutate: vi.fn(), isPending: false }),
  useCreateTask: () => ({ mutate: vi.fn(), isPending: false }),
  useCompleteTask: () => ({ mutate: vi.fn(), isPending: false }),
  useDeleteTask: () => ({ mutate: vi.fn(), isPending: false }),
  useTaskList: () => ({ data: { pages: [] }, isPending: false, isError: false }),
}));

vi.mock('./common', () => ({
  DueDate: () => null,
  useNextPageOnScroll: () => vi.fn(),
  useRepNames: () => new Map([['42', 'Rana Haddad']]),
}));

import { Timeline } from './Activity';

const LOCALES_DIR = path.resolve(import.meta.dirname, '../../../locales');

describe('Timeline stage change entries', () => {
  const sampleItems = [
    {
      id: '3',
      dealId: '10',
      type: 'stage_change',
      outcome: 'won',
      fromStage: 'Proposal',
      toStage: 'Won',
      createdBy: '42',
      occurredAt: String(Math.floor(Date.now() / 1000) - 60),
    },
    {
      id: '2',
      dealId: '10',
      type: 'stage_change',
      outcome: 'lost',
      fromStage: 'Meeting',
      toStage: 'Lost',
      lostReason: 'Price too high',
      createdBy: '42',
      occurredAt: String(Math.floor(Date.now() / 1000) - 120),
    },
    {
      id: '1',
      dealId: '10',
      type: 'stage_change',
      outcome: 'open',
      fromStage: 'Qualified',
      toStage: 'Meeting',
      createdBy: '42',
      occurredAt: String(Math.floor(Date.now() / 1000) - 180),
    },
  ];

  it.each([
    [
      'en',
      'Moved from Qualified to Meeting',
      'Deal lost · Meeting → Lost',
      'Reason: Price too high',
      'Deal won · Proposal → Won',
    ],
    [
      'fr',
      'Déplacée de Qualified à Meeting',
      'Affaire perdue · Meeting → Lost',
      'Raison : Price too high',
      'Affaire gagnée · Proposal → Won',
    ],
    [
      'ar',
      'نُقلت من Qualified إلى Meeting',
      'صفقة خاسرة · Meeting ← Lost',
      'السبب: Price too high',
      'صفقة رابحة · Proposal ← Won',
    ],
  ])(
    'renders normal, lost with reason, and won stage moves in %s',
    async (lang, moved, lost, reason, won) => {
      await initTestI18nFrom(LOCALES_DIR, lang);
      activitiesState.items = sampleItems;

      render(<Timeline subject={{ dealId: '10' }} />);

      expect(screen.getByText(moved)).toBeInTheDocument();
      expect(screen.getByText(lost)).toBeInTheDocument();
      expect(screen.getByText(reason)).toBeInTheDocument();
      expect(screen.getByText(won)).toBeInTheDocument();
      expect(screen.getAllByText('Rana Haddad')).toHaveLength(3);
      expect(
        screen.queryByRole('button', { name: /delete|supprimer|حذف/i })
      ).not.toBeInTheDocument();
    }
  );

  it.each([
    ['en', 'Moved to Meeting', 'Deal lost · Lost', 'Deal won · Won'],
    ['fr', 'Déplacée vers Meeting', 'Affaire perdue · Lost', 'Affaire gagnée · Won'],
    ['ar', 'نُقلت إلى Meeting', 'صفقة خاسرة · Lost', 'صفقة رابحة · Won'],
  ])(
    'renders fallback stage copy when fromStage is omitted in %s',
    async (lang, movedTo, lostTo, wonTo) => {
      await initTestI18nFrom(LOCALES_DIR, lang);
      activitiesState.items = [
        {
          id: '13',
          dealId: '10',
          type: 'stage_change',
          outcome: 'won',
          toStage: 'Won',
          createdBy: '42',
          occurredAt: String(Math.floor(Date.now() / 1000) - 60),
        },
        {
          id: '12',
          dealId: '10',
          type: 'stage_change',
          outcome: 'lost',
          toStage: 'Lost',
          createdBy: '42',
          occurredAt: String(Math.floor(Date.now() / 1000) - 120),
        },
        {
          id: '11',
          dealId: '10',
          type: 'stage_change',
          outcome: 'open',
          toStage: 'Meeting',
          createdBy: '42',
          occurredAt: String(Math.floor(Date.now() / 1000) - 180),
        },
      ];

      render(<Timeline subject={{ dealId: '10' }} />);

      expect(screen.getByText(movedTo)).toBeInTheDocument();
      expect(screen.getByText(lostTo)).toBeInTheDocument();
      expect(screen.getByText(wonTo)).toBeInTheDocument();
    }
  );
});
