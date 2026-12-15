import fs from 'node:fs';
import path from 'node:path';
import type { ReactNode } from 'react';
import { render, screen, waitFor, within } from '@testing-library/react';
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
};

function neverSaved(kind: string): ReasonList {
  return {
    kind,
    version: 0,
    reasons: BUILT_IN[kind].map((code) => ({ code })),
    builtIn: BUILT_IN[kind],
  };
}

function renderPage(): void {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const wrapper = ({ children }: { children: ReactNode }): ReactNode => (
    <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>
  );
  render(<Reasons />, { wrapper });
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
    client.saveReasonList.mockRejectedValue(new Error('conflict'));
    const user = userEvent.setup();
    renderPage();
    const card = await voidCard();
    expect(client.getReasonList).toHaveBeenCalledTimes(3);

    await user.click(within(card).getByRole('button', { name: 'Remove Customer left' }));
    await user.click(within(card).getByRole('button', { name: 'Save' }));

    await waitFor(() => expect(client.getReasonList).toHaveBeenCalledTimes(4));
    expect(client.getReasonList).toHaveBeenLastCalledWith({ kind: 'void' });
    await waitFor(() => expect(within(card).getByText('Customer left')).toBeTruthy());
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

  it('names every built-in reason in each language', () => {
    for (const lang of ['en', 'fr', 'ar']) {
      const settings = JSON.parse(
        fs.readFileSync(path.join(locales, lang, 'settings.json'), 'utf8')
      ) as { reasons: { builtIn: Record<string, Record<string, string>> } };
      for (const [kind, codes] of Object.entries(BUILT_IN)) {
        for (const code of codes) {
          expect(settings.reasons.builtIn[kind]?.[code], `${lang} ${kind}.${code}`).toBeTruthy();
        }
      }
    }
  });
});
