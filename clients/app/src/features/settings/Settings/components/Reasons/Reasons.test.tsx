import path from 'node:path';
import type { ReactNode } from 'react';
import i18next from 'i18next';
import { act, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { ReasonList } from '@voxire/voxie/pos/reason/v1/types';
import { initTestI18nFrom } from '../../../../../../test/i18nTestInstance';
import { createEffectiveAccess } from '../../../../../../test/effectiveAccess';
import { useUserStore } from '../../../../../shared/stores/userStore';

vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));

const client = vi.hoisted(() => ({
  getReasonList: vi.fn(),
  saveReasonList: vi.fn(),
}));

vi.mock('../../../../../shared/lib/clients', () => ({ reasonClient: client }));

import Reasons from './Reasons';
import { REASON_KINDS } from './reasonList';

const locales = path.resolve(import.meta.dirname, '../../../../../locales');

/** The server's built-in reasons, as GET answers them for a list never saved. */
const BUILT_IN: Record<string, string[]> = {
  void: ['entered_by_mistake', 'customer_changed_mind', 'customer_left', 'kitchen_problem'],
  refund: [
    'customer_complaint',
    'wrong_item',
    'quality_issue',
    'service_delay',
    'manager_decision',
  ],
  discount: ['regular_customer', 'service_recovery', 'promotion', 'manager_offer'],
  waste: ['expired', 'damaged', 'made_wrong', 'sample'],
  staff_meal: ['shift_meal', 'team_meal'],
  correction: ['entered_by_mistake', 'duplicate_entry', 'wrong_amount', 'wrong_item'],
  cash: ['small_purchase', 'delivery_cost', 'change_for_till', 'count_correction'],
};

function neverSaved(kind: string): ReasonList {
  return {
    kind,
    version: 0,
    reasons: BUILT_IN[kind].map((code) => ({ code })),
    builtIn: BUILT_IN[kind],
  };
}

function renderPage(): QueryClient {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const wrapper = ({ children }: { children: ReactNode }): ReactNode => (
    <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>
  );
  render(<Reasons />, { wrapper });
  return queryClient;
}

function signIn(options: Parameters<typeof createEffectiveAccess>[1]): void {
  useUserStore.setState({ user: { effectiveAccess: createEffectiveAccess(undefined, options) } });
}

/** The void list once it has loaded: Other is its last row. */
async function voidCard(): Promise<HTMLElement> {
  const card = await screen.findByRole('region', { name: 'Voiding an order' });
  await within(card).findByText('Other');
  return card;
}

beforeEach(async () => {
  vi.clearAllMocks();
  await initTestI18nFrom(locales, 'en');
  client.getReasonList.mockImplementation(({ kind }: { kind: string }) =>
    Promise.resolve({ list: neverSaved(kind) })
  );
});

describe('Reason lists in Dash', () => {
  it('shows each list in the reader language with Other always last', async () => {
    signIn({ isOwner: true });
    renderPage();
    const card = await voidCard();
    const rows = within(card).getAllByRole('listitem');
    expect(rows.map((row) => row.textContent)).toEqual([
      'Entered by mistake',
      'Customer changed their mind',
      'Customer left',
      'Problem in the kitchen',
      'OtherAlways offered last. The cashier has to add a note.',
    ]);
    expect(await screen.findByRole('region', { name: 'Refunding an order' })).toBeTruthy();
    expect(await screen.findByRole('region', { name: 'Discounting an order' })).toBeTruthy();
    expect(within(card).getByRole('button', { name: 'Save' })).toHaveProperty('disabled', true);
  });

  it('names the cash list after the two types at the till that ask for it', async () => {
    signIn({ isOwner: true });
    renderPage();
    const card = await screen.findByRole('region', { name: 'Cash in and Other payout' });
    await within(card).findByText('Other');
    const rows = within(card)
      .getAllByRole('listitem')
      .map((row) => row.textContent);
    expect(rows.slice(0, -1)).toEqual([
      'Small purchase',
      'Delivery or transport',
      'Change for the till',
      'Correcting a count',
    ]);
  });

  it('saves the selected list without discarding edits to other lists', async () => {
    signIn({ dashPermissions: ['hub:business:settings:manage'] });
    client.saveReasonList.mockResolvedValue({
      list: { ...neverSaved('staff_meal'), version: 1, reasons: [{ code: 'team_meal' }] },
    });
    const user = userEvent.setup();
    renderPage();
    const waste = within(await screen.findByRole('region', { name: 'Waste' }));
    const meals = within(await screen.findByRole('region', { name: 'Staff meals' }));
    const corrections = within(await screen.findByRole('region', { name: 'Edits and undos' }));
    await user.click(await waste.findByRole('button', { name: 'Remove Damaged' }));
    await user.click(await corrections.findByRole('button', { name: 'Remove Duplicate entry' }));
    await user.click(await meals.findByRole('button', { name: 'Remove Shift meal' }));
    await user.click(meals.getByRole('button', { name: 'Save' }));
    await waitFor(() =>
      expect(meals.getByRole('button', { name: 'Save' })).toHaveProperty('disabled', true)
    );
    expect(client.saveReasonList).toHaveBeenCalledTimes(1);
    expect(client.saveReasonList).toHaveBeenCalledWith({
      kind: 'staff_meal',
      body: { baseVersion: 0, reasons: [{ code: 'team_meal' }] },
    });
    expect(waste.getByRole('button', { name: 'Put back Damaged' })).toBeTruthy();
    expect(corrections.getByRole('button', { name: 'Put back Duplicate entry' })).toBeTruthy();
  });

  it('saves the whole edited list from the version it was opened at', async () => {
    signIn({ isOwner: true });
    client.getReasonList.mockImplementation(({ kind }: { kind: string }) =>
      Promise.resolve({ list: { ...neverSaved(kind), version: 2 } })
    );
    client.saveReasonList.mockImplementation(({ kind, body }) =>
      Promise.resolve({
        list: { kind, version: 3, reasons: body.reasons, builtIn: BUILT_IN[kind] },
      })
    );
    const user = userEvent.setup();
    renderPage();
    const card = await voidCard();

    await user.click(within(card).getByRole('button', { name: 'Remove Entered by mistake' }));
    await user.click(within(card).getByRole('button', { name: 'Move Problem in the kitchen up' }));
    await user.type(within(card).getByLabelText('Add a reason'), '  Spilled drink ');
    await user.click(within(card).getByRole('button', { name: 'Add' }));
    await user.click(within(card).getByRole('button', { name: 'Save' }));

    await waitFor(() => expect(client.saveReasonList).toHaveBeenCalledTimes(1));
    expect(client.saveReasonList).toHaveBeenCalledWith({
      kind: 'void',
      body: {
        baseVersion: 2,
        reasons: [
          { code: 'customer_changed_mind' },
          { code: 'kitchen_problem' },
          { code: 'customer_left' },
          { label: 'Spilled drink' },
        ],
      },
    });
    await waitFor(() =>
      expect(within(card).getByRole('button', { name: 'Save' })).toHaveProperty('disabled', true)
    );
  });

  it('offers back a removed built-in reason', async () => {
    signIn({ isOwner: true });
    const user = userEvent.setup();
    renderPage();
    const card = await voidCard();
    expect(within(card).queryByText('Put back a built-in reason')).toBeNull();

    await user.click(within(card).getByRole('button', { name: 'Remove Customer left' }));
    await user.click(within(card).getByRole('button', { name: 'Put back Customer left' }));
    expect(within(card).getAllByRole('listitem').at(-2)?.textContent).toBe('Customer left');
  });

  it('says why a reason cannot be added', async () => {
    signIn({ isOwner: true });
    const user = userEvent.setup();
    renderPage();
    const card = await voidCard();
    const input = within(card).getByLabelText('Add a reason');

    await user.type(input, 'other');
    await user.click(within(card).getByRole('button', { name: 'Add' }));
    expect(within(card).getByRole('alert').textContent).toBe(
      'Other is always offered, so it needs no entry.'
    );

    await user.clear(input);
    await user.type(input, 'CUSTOMER LEFT');
    await user.click(within(card).getByRole('button', { name: 'Add' }));
    expect(within(card).queryByRole('alert')).toBeNull();
    await user.type(input, 'customer left');
    await user.click(within(card).getByRole('button', { name: 'Add' }));
    expect(within(card).getByRole('alert').textContent).toBe('That reason is already on the list.');
  });

  it('reads the list again when someone else saved first', async () => {
    signIn({ isOwner: true });
    client.saveReasonList.mockRejectedValue(Object.assign(new Error('conflict'), { status: 409 }));
    const user = userEvent.setup();
    renderPage();
    const card = await voidCard();
    const lists = Object.keys(BUILT_IN).length;
    expect(client.getReasonList).toHaveBeenCalledTimes(lists);
    client.getReasonList.mockResolvedValue({
      list: { ...neverSaved('void'), version: 1, reasons: [{ label: 'Spilled drink' }] },
    });

    await user.click(within(card).getByRole('button', { name: 'Remove Customer left' }));
    await user.click(within(card).getByRole('button', { name: 'Save' }));

    await waitFor(() => expect(client.getReasonList).toHaveBeenCalledTimes(lists + 1));
    expect(client.getReasonList).toHaveBeenLastCalledWith({ kind: 'void' });
    expect(await within(card).findByRole('button', { name: 'Remove Spilled drink' })).toBeTruthy();
    expect(within(card).getByRole('button', { name: 'Save' })).toHaveProperty('disabled', true);
  });

  it('saves from the version the edit started at when a newer one arrives meanwhile', async () => {
    signIn({ isOwner: true });
    client.saveReasonList.mockRejectedValue(Object.assign(new Error('conflict'), { status: 409 }));
    const user = userEvent.setup();
    const queryClient = renderPage();
    const card = await voidCard();

    await user.click(within(card).getByRole('button', { name: 'Remove Customer left' }));
    act(() => {
      queryClient.setQueryData(['reason-lists', 'void'], {
        ...neverSaved('void'),
        version: 2,
        reasons: [{ label: 'Spilled drink' }],
      });
    });
    await user.click(within(card).getByRole('button', { name: 'Save' }));

    await waitFor(() => expect(client.saveReasonList).toHaveBeenCalledTimes(1));
    expect(client.saveReasonList.mock.calls[0]?.[0].body.baseVersion).toBe(0);
  });

  it('keeps the edit when a save fails for any other reason, so it can be saved again', async () => {
    signIn({ isOwner: true });
    client.saveReasonList.mockRejectedValue(Object.assign(new Error('down'), { status: 500 }));
    const user = userEvent.setup();
    renderPage();
    const card = await voidCard();
    const reads = client.getReasonList.mock.calls.length;

    await user.click(within(card).getByRole('button', { name: 'Remove Customer left' }));
    await user.click(within(card).getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(client.saveReasonList).toHaveBeenCalledTimes(1));
    await waitFor(() =>
      expect(within(card).getByRole('button', { name: 'Save' })).toHaveProperty('disabled', false)
    );
    expect(within(card).queryByRole('button', { name: 'Remove Customer left' })).toBeNull();
    expect(client.getReasonList).toHaveBeenCalledTimes(reads);

    await user.click(within(card).getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(client.saveReasonList).toHaveBeenCalledTimes(2));
    expect(client.saveReasonList.mock.calls[1]).toEqual(client.saveReasonList.mock.calls[0]);
  });

  it('takes no edits while a save is on its way', async () => {
    signIn({ isOwner: true });
    client.saveReasonList.mockReturnValue(new Promise(() => undefined));
    const user = userEvent.setup();
    renderPage();
    const card = await voidCard();
    await user.click(within(card).getByRole('button', { name: 'Remove Customer left' }));
    await user.click(within(card).getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(client.saveReasonList).toHaveBeenCalledTimes(1));
    for (const button of within(card).getAllByRole('button')) {
      expect(button).toHaveProperty('disabled', true);
    }
  });

  it('shows the lists without controls to someone who cannot manage settings', async () => {
    signIn({ dashPermissions: ['hub:business:settings:view'] });
    renderPage();
    const card = await voidCard();
    expect(within(card).getByText('Customer left')).toBeTruthy();
    expect(within(card).queryByRole('button')).toBeNull();
    expect(within(card).queryByLabelText('Add a reason')).toBeNull();
    expect(
      screen.getByText('Only people who manage business settings can change the reasons.')
    ).toBeTruthy();
  });

  it.each(['en', 'fr', 'ar'])(
    'translates each list and its built-in reasons in %s',
    async (lang) => {
      await initTestI18nFrom(locales, lang);
      for (const kind of REASON_KINDS) {
        const keys = [
          `settings.reasons.kinds.${kind}.title`,
          `settings.reasons.kinds.${kind}.description`,
          ...BUILT_IN[kind].map((code) => `settings.reasons.builtIn.${kind}.${code}`),
        ];
        for (const key of keys) {
          const text = i18next.getResource(lang, 'settings', key);
          expect(text, key).toMatch(/\S/);
          expect(text, key).not.toBe(key);
        }
      }
    }
  );
});
