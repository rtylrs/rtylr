import path from 'node:path';
import type { ReactNode } from 'react';
import { act, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { initTestI18nFrom } from '../../../../../../test/i18nTestInstance';
import { createEffectiveAccess } from '../../../../../../test/effectiveAccess';
import { useUserStore } from '../../../../../shared/stores/userStore';

vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));

const client = vi.hoisted(() => ({
  getRegisterTypes: vi.fn(),
  setRegisterTypes: vi.fn(),
}));

vi.mock('../../../../../shared/lib/clients', () => ({ businessClient: client }));

import RegisterTypes from './RegisterTypes';

const locales = path.resolve(import.meta.dirname, '../../../../../locales');

/** What the API answers for a business that never saved a selection. */
const DEFAULTS = [
  'expense',
  'paid_out',
  'cash_in',
  'drop',
  'top_up',
  'swap',
  'float',
  'customer_payment',
  'customer_deposit',
];

function renderPage(): void {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false, staleTime: 300_000 } },
  });
  const wrapper = ({ children }: { children: ReactNode }): ReactNode => (
    <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>
  );
  render(<RegisterTypes />, { wrapper });
}

function signIn(options: Parameters<typeof createEffectiveAccess>[1]): void {
  useUserStore.setState({ user: { effectiveAccess: createEffectiveAccess(undefined, options) } });
}

function switchBusiness(id: number): void {
  act(() =>
    useUserStore.setState({
      user: {
        businessId: id,
        effectiveAccess: {
          ...createEffectiveAccess(undefined, { isOwner: true }),
          businessId: String(id),
        },
      },
    })
  );
}

const toggle = (name: string) => screen.getByRole('switch', { name });
const save = () => screen.getByRole('button', { name: 'Save' });

beforeEach(async () => {
  vi.clearAllMocks();
  await initTestI18nFrom(locales, 'en');
  client.getRegisterTypes.mockResolvedValue({ enabledTypes: DEFAULTS });
  client.setRegisterTypes.mockImplementation(async ({ enabledTypes }) => ({ enabledTypes }));
});

describe('Register types settings', () => {
  it('shows the default till types on, and Pay a supplier off, for a business that never chose', async () => {
    signIn({ isOwner: true });
    renderPage();

    const out = await screen.findByRole('group', { name: 'Money out' });
    expect(within(out).getByRole('switch', { name: 'Pay a supplier' })).not.toBeChecked();
    expect(within(out).getByRole('switch', { name: 'Expense' })).toBeChecked();
    expect(within(out).getByRole('switch', { name: 'Other payout' })).toBeChecked();
    for (const name of ['Cash in', 'Drop to safe', 'Top up from safe', 'Swap currencies']) {
      expect(toggle(name)).toBeChecked();
    }
    expect(save()).toBeDisabled();
  });

  it('saves Pay a supplier turned on and keeps the types the page does not show', async () => {
    signIn({ isOwner: true });
    const ui = userEvent.setup();
    renderPage();

    await ui.click(await screen.findByRole('switch', { name: 'Pay a supplier' }));
    expect(toggle('Pay a supplier')).toBeChecked();
    await ui.click(save());

    expect(client.setRegisterTypes).toHaveBeenCalledWith({
      enabledTypes: [
        'supplier_payment',
        'expense',
        'paid_out',
        'cash_in',
        'drop',
        'top_up',
        'swap',
        'float',
        'customer_payment',
        'customer_deposit',
      ],
    });
    expect(await screen.findByRole('status')).toHaveTextContent('Register types saved');
  });

  it('keeps waste, staff meals and used in service off until the owner turns them on', async () => {
    signIn({ isOwner: true });
    renderPage();

    const stock = await screen.findByRole('group', { name: 'Stock' });
    for (const name of ['Waste', 'Staff meal', 'Used in service']) {
      expect(within(stock).getByRole('switch', { name })).not.toBeChecked();
    }
    await userEvent.click(toggle('Waste'));
    await userEvent.click(save());
    await waitFor(() =>
      expect(client.setRegisterTypes).toHaveBeenCalledWith({
        enabledTypes: expect.arrayContaining([...DEFAULTS, 'waste']),
      })
    );
    const { enabledTypes } = client.setRegisterTypes.mock.calls[0][0];
    expect(enabledTypes).not.toContain('staff_meal');
  });

  it('shows every type off after the owner turned them all off', async () => {
    signIn({ isOwner: true });
    client.getRegisterTypes.mockResolvedValue({ enabledTypes: [] });
    renderPage();

    expect(await screen.findByRole('switch', { name: 'Expense' })).not.toBeChecked();
    for (const item of screen.getAllByRole('switch')) expect(item).not.toBeChecked();
    expect(screen.getByText(/Every type is off/)).toBeInTheDocument();
  });

  it.each([
    { isOwner: true },
    { isAdmin: true },
    { dashPermissions: ['hub:business:settings:manage' as const] },
  ])('saves a type turned off and keeps the types the page does not show for %o', async (role) => {
    signIn(role);
    const ui = userEvent.setup();
    renderPage();

    await ui.click(await screen.findByRole('switch', { name: 'Other payout' }));
    expect(toggle('Other payout')).not.toBeChecked();
    await ui.click(save());

    expect(client.setRegisterTypes).toHaveBeenCalledWith({
      enabledTypes: [
        'expense',
        'cash_in',
        'drop',
        'top_up',
        'swap',
        'float',
        'customer_payment',
        'customer_deposit',
      ],
    });
    expect(await screen.findByRole('status')).toHaveTextContent('Register types saved');
    expect(toggle('Other payout')).not.toBeChecked();
    expect(save()).toBeDisabled();
  });

  it('sends an empty list when every type is turned off', async () => {
    signIn({ isOwner: true });
    client.getRegisterTypes.mockResolvedValue({ enabledTypes: ['expense'] });
    const ui = userEvent.setup();
    renderPage();

    await ui.click(await screen.findByRole('switch', { name: 'Expense' }));
    await ui.click(save());
    expect(client.setRegisterTypes).toHaveBeenCalledWith({ enabledTypes: [] });
  });

  it('puts a change back with Discard changes', async () => {
    signIn({ isOwner: true });
    const ui = userEvent.setup();
    renderPage();

    await ui.click(await screen.findByRole('switch', { name: 'Drop to safe' }));
    await ui.click(screen.getByRole('button', { name: 'Discard changes' }));
    expect(toggle('Drop to safe')).toBeChecked();
    expect(save()).toBeDisabled();
    expect(client.setRegisterTypes).not.toHaveBeenCalled();
  });

  it('says so when saving fails and keeps the change to try again', async () => {
    signIn({ isOwner: true });
    client.setRegisterTypes.mockRejectedValueOnce(new Error('offline'));
    const ui = userEvent.setup();
    renderPage();

    await ui.click(await screen.findByRole('switch', { name: 'Swap currencies' }));
    await ui.click(save());
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'The Register types could not be saved.'
    );
    expect(toggle('Swap currencies')).not.toBeChecked();
    expect(save()).toBeEnabled();

    await ui.click(save());
    expect(await screen.findByRole('status')).toHaveTextContent('Register types saved');
    expect(client.setRegisterTypes).toHaveBeenCalledTimes(2);
  });

  it('offers to try again rather than showing every type off when the read fails', async () => {
    signIn({ isOwner: true });
    client.getRegisterTypes.mockRejectedValueOnce(new Error('offline'));
    const ui = userEvent.setup();
    renderPage();

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'The Register types could not be loaded.'
    );
    expect(screen.queryByRole('switch')).toBeNull();
    await ui.click(screen.getByRole('button', { name: 'Try again' }));
    expect(await screen.findByRole('switch', { name: 'Expense' })).toBeChecked();
  });

  it('treats an answer without the list as a failure, not as every type off', async () => {
    signIn({ isOwner: true });
    client.getRegisterTypes.mockResolvedValue({});
    renderPage();

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'The Register types could not be loaded.'
    );
    expect(screen.queryByRole('switch')).toBeNull();
  });

  it('lets a member who can view business settings read the types but not change them', async () => {
    signIn({ dashPermissions: ['hub:business:settings:view'] });
    renderPage();

    expect(await screen.findByRole('switch', { name: 'Expense' })).toBeDisabled();
    expect(screen.queryByRole('button', { name: 'Save' })).toBeNull();
    expect(screen.getByText(/Only people who manage business settings/)).toBeInTheDocument();
  });

  it('never asks for the types without view or manage access', async () => {
    signIn({});
    renderPage();

    expect(await screen.findByText(/You need access to business settings/)).toBeInTheDocument();
    expect(client.getRegisterTypes).not.toHaveBeenCalled();
    expect(screen.queryByRole('switch')).toBeNull();
  });

  it('never shows the last business its selection after a switch', async () => {
    signIn({ isOwner: true });
    client.getRegisterTypes.mockResolvedValueOnce({ enabledTypes: ['expense'] });
    renderPage();
    expect(await screen.findByRole('switch', { name: 'Drop to safe' })).not.toBeChecked();

    let answer: (value: unknown) => void = () => undefined;
    client.getRegisterTypes.mockReturnValueOnce(
      new Promise((resolve) => {
        answer = resolve;
      })
    );
    switchBusiness(2);
    await waitFor(() => expect(screen.queryByRole('switch')).toBeNull());
    await act(async () => answer({ enabledTypes: ['drop'] }));
    expect(await screen.findByRole('switch', { name: 'Drop to safe' })).toBeChecked();
    expect(toggle('Expense')).not.toBeChecked();
  });

  it('keeps a save that ends after a business switch out of the new business', async () => {
    signIn({ isOwner: true });
    let finish: () => void = () => undefined;
    client.setRegisterTypes.mockImplementationOnce(
      ({ enabledTypes }) =>
        new Promise((resolve) => {
          finish = () => resolve({ enabledTypes });
        })
    );
    const ui = userEvent.setup();
    renderPage();

    await ui.click(await screen.findByRole('switch', { name: 'Expense' }));
    await ui.dblClick(save());
    expect(client.setRegisterTypes).toHaveBeenCalledTimes(1);
    expect(toggle('Cash in')).toBeDisabled();

    client.getRegisterTypes.mockResolvedValue({ enabledTypes: ['swap'] });
    switchBusiness(2);
    expect(await screen.findByRole('switch', { name: 'Swap currencies' })).toBeChecked();
    await act(async () => finish());
    expect(toggle('Expense')).not.toBeChecked();
    expect(toggle('Swap currencies')).toBeChecked();
    expect(screen.queryByRole('status')).toBeNull();
  });

  it.each([
    ['fr', 'Dépense', 'Enregistrer'],
    ['ar', 'مصروف', 'حفظ'],
  ])('reads and saves in %s', async (lang, expense, action) => {
    await initTestI18nFrom(locales, lang);
    signIn({ isAdmin: true });
    const ui = userEvent.setup();
    renderPage();

    await ui.click(await screen.findByRole('switch', { name: expense }));
    await ui.click(screen.getByRole('button', { name: action }));
    expect(client.setRegisterTypes).toHaveBeenCalledWith({
      enabledTypes: DEFAULTS.filter((id) => id !== 'expense'),
    });
  });
});
