import React from 'react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { render as renderPlain, screen } from '@testing-library/react';
import path from 'node:path';
import { beforeAll, describe, expect, it, vi } from 'vitest';
import { initTestI18nFrom } from '../../../../../test/i18nTestInstance';

let stats: Record<string, unknown> = {};

vi.mock('@tanstack/react-router', () => ({ useNavigate: () => vi.fn() }));
vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));
vi.mock('./data/queries', async (importOriginal) => {
  const idle = () => ({ data: undefined, isError: false, isPending: false, mutate: vi.fn() });
  return {
    ...(await importOriginal<typeof import('./data/queries')>()),
    useReps: () => ({ data: [] }),
    useDealStats: () => ({ data: stats }),
    useDealBoard: idle,
    useMoveDeal: idle,
    useCreateDeal: idle,
    useWinDeal: idle,
    useLoseDeal: idle,
    usePipelines: idle,
  };
});
vi.mock('./components/common', async (importOriginal) => ({
  ...(await importOriginal<typeof import('./components/common')>()),
  useMoney: () => (value?: string | number) => `$${Number(value ?? 0)}`,
}));

import Deals from './Deals';

const render = (ui: React.ReactElement) =>
  renderPlain(<QueryClientProvider client={new QueryClient()}>{ui}</QueryClientProvider>);

const none = {
  openDeals: 0,
  openAmount: '0.00',
  weightedAmount: '0.00',
  wonThisMonth: 0,
  wonAmountThisMonth: '0.00',
  winRate: 0,
  closedDeals: 0,
  averageDaysToWin: 0,
  averageWonAmount: '0.00',
};

beforeAll(async () => {
  await initTestI18nFrom(path.resolve(__dirname, '../../locales'));
});

describe('deal stat tiles', () => {
  it('shows dashes and hints when nothing is open or closed', () => {
    stats = none;
    const { container } = render(<Deals />);
    expect(screen.getByText('No deals closed in the last 90 days')).toBeInTheDocument();
    expect(screen.getByText('No deals won yet this month')).toBeInTheDocument();
    expect(container).not.toHaveTextContent('$0');
    expect(container).not.toHaveTextContent('0%');
    expect(container).not.toHaveTextContent('on average');
  });

  it('shows a real zero for deals without a value', () => {
    stats = { ...none, openDeals: 2, wonThisMonth: 1, closedDeals: 1, winRate: 100 };
    render(<Deals />);
    expect(screen.getAllByText('$0')).toHaveLength(3);
    expect(screen.queryByText('–')).not.toBeInTheDocument();
  });

  it('shows the win rate of an API that does not send the closed deals yet', () => {
    stats = { ...none, closedDeals: undefined, winRate: 50 };
    render(<Deals />);
    expect(screen.getByText('50%')).toBeInTheDocument();
  });

  it('shows a real 0% when every closed deal was lost', () => {
    stats = { ...none, closedDeals: 2 };
    const { container } = render(<Deals />);
    expect(screen.getByText('0%')).toBeInTheDocument();
    expect(
      screen.getByText('None of the deals closed in the last 90 days were won')
    ).toBeInTheDocument();
    expect(container).not.toHaveTextContent('on average');
  });
});
