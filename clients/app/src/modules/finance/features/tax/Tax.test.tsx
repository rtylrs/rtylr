import React from 'react';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, expect, it, vi } from 'vitest';
import type { EffectiveAccess } from '@voxire/types';
import type { TaxConfig } from '../../shared/services/financeApi';

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string, vars?: Record<string, string>) => (vars?.name ? `${key}:${vars.name}` : key),
  }),
}));

vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));
vi.mock('sonner', () => ({ toast: { success: vi.fn(), error: vi.fn() } }));

const create = vi.fn();
const setDefault = vi.fn();
let rates: TaxConfig[] = [];

vi.mock('../../shared/hooks/useTax', () => ({
  useTaxConfig: () => ({ data: rates, isLoading: false, isError: false, refetch: vi.fn() }),
  useCreateTaxConfig: () => ({ mutateAsync: create, isPending: false }),
  useSetDefaultTaxConfig: () => ({ mutateAsync: setDefault, isPending: false }),
}));

import Tax from './Tax';
import { useUserStore } from '../../../../shared/stores/userStore';
import { createEffectiveAccess } from '../../../../../test/effectiveAccess';

const manager = createEffectiveAccess('finance', {
  permissions: ['finance:reports:view', 'finance:tax:configure'],
});
const viewer = createEffectiveAccess('finance', { permissions: ['finance:reports:view'] });

function signIn(effectiveAccess: EffectiveAccess): void {
  useUserStore.setState({ user: { effectiveAccess } });
}

const vat: TaxConfig = { id: '7', name: 'VAT', rate: 11, isDefault: false };
const reduced: TaxConfig = { id: '8', name: 'Reduced', rate: 5, isDefault: false };

beforeEach(() => {
  create.mockReset().mockResolvedValue({});
  setDefault.mockReset().mockResolvedValue({});
  rates = [];
  signIn(manager);
});

it('marks the default rate and offers to make each other rate the default', async () => {
  rates = [{ ...vat, isDefault: true }, reduced];
  render(<Tax />);

  const vatRow = screen.getByText('VAT').closest('tr') as HTMLElement;
  expect(vatRow).toHaveTextContent('financeTax.defaultBadge');
  expect(screen.queryByRole('button', { name: 'financeTax.makeDefaultFor:VAT' })).toBeNull();
  expect(screen.queryByRole('status')).toBeNull();

  fireEvent.click(screen.getByRole('button', { name: 'financeTax.makeDefaultFor:Reduced' }));
  await waitFor(() => expect(setDefault).toHaveBeenCalledWith('8'));
});

it('says new invoice lines start untaxed while no rate is the default', () => {
  rates = [vat];
  render(<Tax />);

  expect(screen.getByRole('status')).toHaveTextContent('financeTax.noDefault');
  expect(screen.getByRole('button', { name: 'financeTax.makeDefaultFor:VAT' })).toBeEnabled();
});

it('shows a viewer which rate is missing a default without a way to change it', () => {
  signIn(viewer);
  rates = [vat];
  render(<Tax />);

  expect(screen.getByRole('status')).toHaveTextContent('financeTax.noDefaultReadOnly');
  expect(screen.queryByRole('button', { name: /makeDefault/ })).toBeNull();
  expect(screen.queryByLabelText('financeTax.addAsDefault')).toBeNull();
});

// Submits the form itself: jsdom's constraint check rejects some decimal
// steps a browser accepts, and the page runs its own check on submit.
const add = (): void => {
  fireEvent.submit(screen.getByRole('button', { name: /financeTax.ratesEmptyCta/ }));
};

function fillRate(name: string, rate: string): void {
  fireEvent.change(screen.getByLabelText('financeTax.rateName'), { target: { value: name } });
  fireEvent.change(screen.getByLabelText('financeTax.rateValue'), { target: { value: rate } });
}

it('adds a rate as the default only when asked', async () => {
  render(<Tax />);

  fillRate('VAT', '11');
  fireEvent.click(screen.getByLabelText('financeTax.addAsDefault'));
  add();
  await waitFor(() =>
    expect(create).toHaveBeenCalledWith({ name: 'VAT', rate: 11, isDefault: true })
  );
  await waitFor(() => expect(screen.getByLabelText('financeTax.addAsDefault')).not.toBeChecked());

  fillRate('Reduced', '5');
  add();
  await waitFor(() =>
    expect(create).toHaveBeenLastCalledWith({ name: 'Reduced', rate: 5, isDefault: false })
  );
});

it('refuses a rate above 100 before it reaches the service', () => {
  render(<Tax />);

  fillRate('Typo', '110');
  add();
  expect(create).not.toHaveBeenCalled();
});
