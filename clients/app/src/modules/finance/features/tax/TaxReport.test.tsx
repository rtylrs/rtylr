import React from 'react';
import { render, screen } from '@testing-library/react';
import { beforeEach, expect, it, vi } from 'vitest';
import type { EffectiveAccess } from '@voxire/types';

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}));

vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));

vi.mock('@tanstack/react-router', () => ({
  Link: ({ to, children }: { to: string; children: React.ReactNode }) => (
    <a href={to}>{children}</a>
  ),
}));

vi.mock('@tanstack/react-query', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  useQuery: () => ({
    data: { tax_collected: 0, tax_owed: 0 },
    error: null,
    isError: false,
    isFetching: false,
    isPending: false,
    refetch: vi.fn(),
  }),
}));

import TaxReport from './TaxReport';
import { useUserStore } from '../../../../shared/stores/userStore';
import { createEffectiveAccess } from '../../../../../test/effectiveAccess';

function signIn(effectiveAccess: EffectiveAccess): void {
  useUserStore.setState({ user: { effectiveAccess } });
}

beforeEach(() => useUserStore.setState({ user: null }));

const manageRates = () => screen.queryByRole('link', { name: 'financeTax.report.manageRates' });

it.each<[string, EffectiveAccess]>([
  ['the owner', createEffectiveAccess('finance', { isOwner: true })],
  ['an admin', createEffectiveAccess('finance', { isAdmin: true })],
  [
    'a Finance Manager',
    createEffectiveAccess('finance', {
      permissions: ['finance:reports:view', 'finance:tax:configure'],
    }),
  ],
])('takes %s from the empty report to the tax rates', (_who, access) => {
  signIn(access);
  render(<TaxReport />);
  expect(manageRates()).toHaveAttribute('href', '/finance/tax');
});

it('shows a viewer the empty report without a way to rates they cannot open', () => {
  signIn(createEffectiveAccess('finance', { permissions: ['finance:reports:view'] }));
  render(<TaxReport />);
  expect(screen.getByText(/financeTax\.report\.nothingYet/)).toBeInTheDocument();
  expect(manageRates()).not.toBeInTheDocument();
});
