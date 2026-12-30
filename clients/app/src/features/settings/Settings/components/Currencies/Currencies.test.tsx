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
  getCurrencySettings: vi.fn(),
  setCurrencySettings: vi.fn(),
  listCurrencies: vi.fn(),
  listSupportedCurrencies: vi.fn(),
  listExchangeRates: vi.fn(),
  listExchangeRateChanges: vi.fn(),
  addCurrency: vi.fn(),
  removeCurrency: vi.fn(),
  setExchangeRate: vi.fn(),
  clearExchangeRate: vi.fn(),
}));

vi.mock('../../../../../shared/lib/clients', () => ({ currencyClient: client }));

import Currencies from './Currencies';

const locales = path.resolve(import.meta.dirname, '../../../../../locales');

function renderPage(): void {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false, staleTime: 300_000 } },
  });
  const wrapper = ({ children }: { children: ReactNode }): ReactNode => (
    <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>
  );
  render(<Currencies />, { wrapper });
}

function signIn(options: Parameters<typeof createEffectiveAccess>[1]): void {
  useUserStore.setState({ user: { effectiveAccess: createEffectiveAccess(undefined, options) } });
}

/** A POS manager who may approve cash, for every location or for one only. */
function signInPosManager(scope: 'business' | 'one location'): void {
  const access = createEffectiveAccess('pos', {
    permissions: ['pos:cash:approve'],
    dashPermissions: ['hub:business:settings:view'],
  });
  if (scope === 'one location') {
    access.apps[0]!.permissionScopes['pos:cash:approve'] = [
      { scopeType: 'pos_location', scopeId: '3' },
    ];
  }
  useUserStore.setState({ user: { effectiveAccess: access } });
}

beforeEach(async () => {
  vi.clearAllMocks();
  await initTestI18nFrom(locales, 'en');
  client.getCurrencySettings.mockResolvedValue({ registerRateGapPercent: '5' });
  client.setCurrencySettings.mockResolvedValue({ registerRateGapPercent: '2.5' });
  client.listCurrencies.mockResolvedValue({
    currencies: [
      { code: 'USD', minorUnits: 2, isBase: true },
      { code: 'LBP', minorUnits: 2, isBase: false },
      { code: 'KWD', minorUnits: 3, isBase: false },
    ],
  });
  client.listExchangeRates.mockResolvedValue({
    baseCurrency: 'USD',
    rates: [
      {
        code: 'LBP',
        rate: '90000',
        source: 'manual',
        autoRate: '89500',
        rateAt: '2026-12-14T09:00:00Z',
      },
      { code: 'KWD', source: 'none' },
    ],
  });
  client.listSupportedCurrencies.mockResolvedValue({
    currencies: [
      { code: 'EUR', minorUnits: 2 },
      { code: 'KWD', minorUnits: 3 },
      { code: 'LBP', minorUnits: 2 },
      { code: 'USD', minorUnits: 2 },
    ],
  });
  client.addCurrency.mockResolvedValue({ currency: { code: 'EUR', minorUnits: 2, isBase: false } });
  client.clearExchangeRate.mockResolvedValue({
    rate: { code: 'LBP', rate: '89500', source: 'auto' },
  });
  client.setExchangeRate.mockResolvedValue({
    rate: { code: 'KWD', rate: '0.3075', source: 'manual' },
  });
  client.removeCurrency.mockResolvedValue({ message: 'ok' });
  client.listExchangeRateChanges.mockResolvedValue({
    changes: [
      {
        id: '2',
        previousRate: '89500',
        rate: '90000',
        source: 'manual',
        changedAt: '2026-12-14T09:00:00Z',
      },
    ],
  });
});

describe('Currencies settings', () => {
  it('shows the base, the rate in use beside the automatic one, and a currency with no rate', async () => {
    signIn({ isOwner: true });
    renderPage();

    expect(await screen.findByText('1 USD = 90,000 LBP')).toBeInTheDocument();
    expect(screen.getByText('Base')).toBeInTheDocument();
    expect(screen.getByText('89,500')).toBeInTheDocument();
    expect(screen.getByText('No rate yet')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Remove USD' })).toBeNull();
  });

  it('sends a typed override as the exact rate text the API takes', async () => {
    signIn({ isOwner: true });
    const ui = userEvent.setup();
    renderPage();

    await ui.click(await screen.findByRole('button', { name: 'Override rate for KWD' }));
    const input = screen.getByLabelText('Rate: how many KWD 1 USD buys');
    await ui.type(input, '0.3075');
    await ui.click(screen.getByRole('button', { name: 'Save' }));

    expect(client.setExchangeRate).toHaveBeenCalledWith({ code: 'KWD', rate: '0.3075' });
  });

  it('opens a French override on the saved rate in French, ready to save as is', async () => {
    await initTestI18nFrom(locales, 'fr');
    client.listExchangeRates.mockResolvedValue({
      baseCurrency: 'USD',
      rates: [{ code: 'KWD', rate: '0.3075', source: 'manual', rateAt: '2026-12-14T09:00:00Z' }],
    });
    signIn({ isOwner: true });
    const ui = userEvent.setup();
    renderPage();

    await ui.click(await screen.findByRole('button', { name: 'Définir un taux manuel pour KWD' }));
    expect(screen.getByLabelText('Taux : combien de KWD pour 1 USD')).toHaveValue('0,3075');
    await ui.click(screen.getByRole('button', { name: 'Enregistrer' }));

    expect(client.setExchangeRate).toHaveBeenCalledWith({ code: 'KWD', rate: '0.3075' });
  });

  const OVERRIDE_LBP = {
    en: 'Override rate for LBP',
    ar: 'تحديد سعر يدوي للعملة LBP',
    fr: 'Définir un taux manuel pour LBP',
  };

  it.each([
    ['fr', '89,500', '1 USD = 89,5 LBP', '100 USD = 8 950 LBP', '89.500'],
    ['fr', '1,234', '1 USD = 1,234 LBP', '100 USD = 123,4 LBP', '1.234'],
    ['fr', '89500', '1 USD = 89 500 LBP', '100 USD = 8 950 000 LBP', '89500'],
    ['en', '89,500', '1 USD = 89,500 LBP', '100 USD = 8,950,000 LBP', '89500'],
    ['ar', '89,500', '1 USD = 89,500 LBP', '100 USD = 8,950,000 LBP', '89500'],
  ] as const)(
    'says in %s how %s is read before it is saved',
    async (locale, typed, one, hundred, rate) => {
      await initTestI18nFrom(locales, locale);
      signIn({ isOwner: true });
      const ui = userEvent.setup();
      renderPage();

      await ui.click(await screen.findByRole('button', { name: OVERRIDE_LBP[locale] }));
      const input = screen.getByRole('textbox', { name: /LBP/ });
      await ui.clear(input);
      await ui.type(input, typed);

      const line = document.getElementById(input.getAttribute('aria-describedby') ?? '');
      expect(line).toContainElement(screen.getByText(one));
      expect(line).toContainElement(screen.getByText(hundred));
      expect(client.setExchangeRate).not.toHaveBeenCalled();
      await ui.type(input, '{Enter}');
      expect(client.setExchangeRate).toHaveBeenCalledWith({ code: 'LBP', rate });
    }
  );

  it('says nothing about a rate it refuses', async () => {
    signIn({ isOwner: true });
    const ui = userEvent.setup();
    renderPage();

    await ui.click(await screen.findByRole('button', { name: 'Override rate for KWD' }));
    const input = screen.getByLabelText('Rate: how many KWD 1 USD buys');
    expect(screen.queryByText(/This will be saved as/)).not.toBeInTheDocument();
    await ui.type(input, '0.3075');
    expect(screen.getByText(/This will be saved as/)).toBeInTheDocument();
    expect(input).toHaveAccessibleDescription(/1 USD = 0.3075 KWD.*100 USD = 30.75 KWD/);
    for (const refused of ['0', '0,3075', 'abc']) {
      await ui.clear(input);
      await ui.type(input, refused);
      expect(screen.queryByText(/This will be saved as/)).not.toBeInTheDocument();
    }
  });

  it('reads a pasted English rate with a thousands separator as the whole number', async () => {
    signIn({ isOwner: true });
    const ui = userEvent.setup();
    renderPage();

    await ui.click(await screen.findByRole('button', { name: 'Override rate for LBP' }));
    const input = screen.getByLabelText('Rate: how many LBP 1 USD buys');
    await ui.clear(input);
    await ui.type(input, '90,000');
    await ui.click(screen.getByRole('button', { name: 'Save' }));

    expect(client.setExchangeRate).toHaveBeenCalledWith({ code: 'LBP', rate: '90000' });
  });

  it('refuses an English rate with a misplaced comma rather than guessing', async () => {
    signIn({ isOwner: true });
    const ui = userEvent.setup();
    renderPage();

    await ui.click(await screen.findByRole('button', { name: 'Override rate for KWD' }));
    await ui.type(screen.getByLabelText('Rate: how many KWD 1 USD buys'), '0,3075');

    expect(screen.getByRole('button', { name: 'Save' })).toBeDisabled();
    expect(client.setExchangeRate).not.toHaveBeenCalled();
  });

  it('goes back to the automatic rate', async () => {
    signIn({ isOwner: true });
    const ui = userEvent.setup();
    renderPage();

    await ui.click(await screen.findByRole('button', { name: 'Use the automatic rate for LBP' }));

    expect(client.clearExchangeRate).toHaveBeenCalledWith({ code: 'LBP' });
  });

  it('offers only the currencies the API accepts and not yet taken', async () => {
    signIn({ isOwner: true });
    const ui = userEvent.setup();
    renderPage();

    const select = await screen.findByLabelText('Add a currency');
    await within(select).findByRole('option', { name: 'Euro (EUR)' });
    const offered = within(select)
      .getAllByRole('option')
      .map((option) => (option as HTMLOptionElement).value)
      .filter(Boolean);
    expect(offered).toEqual(['EUR']);

    await ui.selectOptions(select, 'EUR');
    await ui.click(screen.getByRole('button', { name: 'Add' }));
    expect(client.addCurrency).toHaveBeenCalledWith({ code: 'EUR' });
  });

  it('says so when the list of currencies to add cannot be loaded', async () => {
    client.listSupportedCurrencies.mockRejectedValue(new Error('offline'));
    signIn({ isOwner: true });
    renderPage();

    expect(
      await screen.findByText('The list of currencies could not be loaded.')
    ).toBeInTheDocument();
    expect(screen.queryByLabelText('Add a currency')).toBeNull();
  });

  it('refuses a rate the API would refuse without sending it', async () => {
    signIn({ isOwner: true });
    const ui = userEvent.setup();
    renderPage();

    await ui.click(await screen.findByRole('button', { name: 'Override rate for KWD' }));
    await ui.type(screen.getByLabelText('Rate: how many KWD 1 USD buys'), '0');

    expect(screen.getByRole('alert')).toHaveTextContent('Enter a number above 0');
    expect(screen.getByRole('button', { name: 'Save' })).toBeDisabled();
    expect(client.setExchangeRate).not.toHaveBeenCalled();
  });

  it('asks once more before removing a currency', async () => {
    signIn({ isOwner: true });
    const ui = userEvent.setup();
    renderPage();

    await ui.click(await screen.findByRole('button', { name: 'Remove LBP' }));
    expect(client.removeCurrency).not.toHaveBeenCalled();
    await ui.click(screen.getByRole('button', { name: 'Yes, remove LBP' }));

    expect(client.removeCurrency).toHaveBeenCalledWith({ code: 'LBP' });
  });

  it('shows a rate history newest first on request', async () => {
    signIn({ isOwner: true });
    const ui = userEvent.setup();
    renderPage();

    const history = await screen.findByRole('button', { name: 'History for LBP' });
    expect(screen.getByRole('button', { name: 'History for KWD' })).toBeInTheDocument();
    await ui.click(history);
    expect(screen.getByRole('button', { name: 'Hide history for LBP' })).toHaveAttribute(
      'aria-controls',
      'rate-history-LBP'
    );

    const entry = await screen.findByText('89,500 → 90,000');
    expect(within(entry.closest('li') as HTMLElement).getByText('Override')).toBeInTheDocument();
    expect(client.listExchangeRateChanges).toHaveBeenCalledWith({
      code: 'LBP',
      pageSize: 20,
      beforeId: undefined,
    });
  });

  it('pages through the history from the last cursor', async () => {
    client.listExchangeRateChanges
      .mockResolvedValueOnce({
        changes: [
          {
            id: '9',
            previousRate: '89500',
            rate: '90000',
            source: 'manual',
            changedAt: '2026-12-14T09:00:00Z',
          },
        ],
        nextBeforeId: '9',
      })
      .mockResolvedValueOnce({
        changes: [
          {
            id: '4',
            previousRate: '89000',
            rate: '89500',
            source: 'auto',
            changedAt: '2026-12-13T01:30:00Z',
          },
        ],
      });
    signIn({ isOwner: true });
    const ui = userEvent.setup();
    renderPage();

    await ui.click(await screen.findByRole('button', { name: 'History for LBP' }));
    await ui.click(await screen.findByRole('button', { name: 'Load more' }));

    expect(await screen.findByText('89,000 → 89,500')).toBeInTheDocument();
    expect(client.listExchangeRateChanges).toHaveBeenLastCalledWith({
      code: 'LBP',
      pageSize: 20,
      beforeId: '9',
    });
    expect(screen.queryByRole('button', { name: 'Load more' })).toBeNull();
  });

  it('lets a member read the rates but change nothing', async () => {
    signIn({ dashPermissions: ['hub:business:settings:view'] });
    renderPage();

    expect(await screen.findByText('1 USD = 90,000 LBP')).toBeInTheDocument();
    expect(screen.queryAllByRole('button', { name: /^Override rate for / })).toHaveLength(0);
    expect(screen.queryByRole('button', { name: 'Remove LBP' })).toBeNull();
    expect(screen.queryByLabelText('Add a currency')).toBeNull();
    expect(screen.getByText(/Only people who manage business settings/)).toBeInTheDocument();
  });

  it('lets a member who manages business settings change rates', async () => {
    signIn({ dashPermissions: ['hub:business:settings:manage'] });
    renderPage();

    expect(await screen.findAllByRole('button', { name: /^Override rate for / })).toHaveLength(2);
  });

  it('lets a POS manager for every location override rates but not change currencies', async () => {
    signInPosManager('business');
    renderPage();

    expect(await screen.findAllByRole('button', { name: /^Override rate for / })).toHaveLength(2);
    expect(screen.queryByRole('button', { name: 'Remove LBP' })).toBeNull();
    expect(screen.queryByLabelText('Add a currency')).toBeNull();
  });

  it('keeps a POS manager of one location read-only, as the API does', async () => {
    signInPosManager('one location');
    renderPage();

    expect(await screen.findByText('1 USD = 90,000 LBP')).toBeInTheDocument();
    expect(screen.queryAllByRole('button', { name: /^Override rate for / })).toHaveLength(0);
  });
});

describe('Register rate review', () => {
  const label = 'Flag differences above (%)';
  const save = () => screen.getByRole('button', { name: 'Save threshold' });

  it.each([
    { isOwner: true },
    { isAdmin: true },
    { dashPermissions: ['hub:business:settings:manage'] },
  ])('saves an exact threshold and reloads the setting for %o', async (role) => {
    signIn(role);
    const ui = userEvent.setup();
    renderPage();
    const input = await screen.findByLabelText(label);
    expect(input).toHaveValue('5');
    expect(save()).toBeDisabled();
    await ui.clear(input);
    await ui.type(input, '2.50');
    client.getCurrencySettings.mockResolvedValue({ registerRateGapPercent: '2.5' });
    await ui.click(save());
    expect(client.setCurrencySettings).toHaveBeenCalledWith({ registerRateGapPercent: '2.50' });
    await waitFor(() => expect(client.getCurrencySettings).toHaveBeenCalledTimes(2));
    expect(input).toHaveValue('2.5');
  });

  it.each([
    ['fr', 'Signaler les écarts supérieurs à (%)', 'Enregistrer le seuil', '2,50'],
    ['ar', 'مراجعة الفروق التي تتجاوز (%)', 'حفظ الحدّ', '٢٫٥٠'],
  ])('accepts localized review thresholds in %s', async (lang, field, action, value) => {
    await initTestI18nFrom(locales, lang);
    signIn({ isAdmin: true });
    const ui = userEvent.setup();
    renderPage();
    const input = await screen.findByLabelText(field);
    await ui.clear(input);
    await ui.type(input, value);
    await ui.click(screen.getByRole('button', { name: action }));
    expect(client.setCurrencySettings).toHaveBeenCalledWith({ registerRateGapPercent: '2.50' });
  });

  it('lets a POS rate approver with view access read a saved zero but never edit it', async () => {
    signInPosManager('business');
    client.getCurrencySettings.mockResolvedValue({ registerRateGapPercent: '0' });
    renderPage();
    expect(await screen.findByLabelText(label)).toHaveValue('0');
    expect(screen.getByLabelText(label)).toHaveAttribute('readonly');
    expect(screen.queryByRole('button', { name: 'Save threshold' })).toBeNull();
  });

  it('never requests settings without view or manage access', async () => {
    signIn({});
    renderPage();
    await screen.findByText('1 USD = 90,000 LBP');
    expect(client.getCurrencySettings).not.toHaveBeenCalled();
    expect(screen.queryByLabelText(label)).toBeNull();
  });

  it('offers retry rather than assuming the default when the read fails', async () => {
    signIn({ isAdmin: true });
    client.getCurrencySettings.mockRejectedValueOnce(new Error('offline'));
    const ui = userEvent.setup();
    renderPage();
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'The review threshold could not be loaded.'
    );
    expect(screen.queryByLabelText(label)).toBeNull();
    await ui.click(screen.getByRole('button', { name: 'Try again' }));
    expect(await screen.findByLabelText(label)).toHaveValue('5');
  });

  it('rejects excess precision and retains zero for retry when saving fails', async () => {
    signIn({ isOwner: true });
    client.setCurrencySettings.mockRejectedValueOnce(new Error('offline'));
    const ui = userEvent.setup();
    renderPage();
    const input = await screen.findByLabelText(label);
    await ui.clear(input);
    await ui.type(input, '0.001');
    expect(save()).toBeDisabled();
    expect(input).toHaveAttribute('aria-invalid', 'true');
    await ui.clear(input);
    expect(save()).toBeDisabled();
    expect(screen.queryByRole('alert')).toBeNull();
    expect(input).toHaveAttribute('aria-invalid', 'false');
    await ui.type(input, '0');
    await ui.click(save());
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'The review threshold could not be saved.'
    );
    expect(input).toHaveValue('0');
    expect(save()).toBeEnabled();
    expect(client.setCurrencySettings).toHaveBeenCalledWith({ registerRateGapPercent: '0' });
  });

  it('does not write an equivalent percentage or trust malformed settings', async () => {
    signIn({ isOwner: true });
    client.getCurrencySettings
      .mockResolvedValueOnce({ registerRateGapPercent: 'oops' })
      .mockResolvedValue({ registerRateGapPercent: '2.5' });
    const ui = userEvent.setup();
    renderPage();
    await ui.click(await screen.findByRole('button', { name: 'Try again' }));
    const input = await screen.findByLabelText(label);
    await ui.clear(input);
    await ui.type(input, '002.50');
    expect(save()).toBeDisabled();
    expect(client.setCurrencySettings).not.toHaveBeenCalled();
  });

  it('cancels a pending read when changing to a different business', async () => {
    signIn({ isOwner: true });
    client.getCurrencySettings.mockImplementationOnce(() => new Promise(() => {}));
    renderPage();
    await waitFor(() => expect(client.getCurrencySettings).toHaveBeenCalledTimes(1));
    const signal = client.getCurrencySettings.mock.calls[0]?.[1]?.signal;
    act(() =>
      useUserStore.setState({
        user: {
          businessId: 2,
          effectiveAccess: {
            ...createEffectiveAccess(undefined, { isOwner: true }),
            businessId: '2',
          },
        },
      })
    );
    expect(await screen.findByLabelText(label)).toHaveValue('5');
    expect(signal.aborted).toBe(true);
  });

  it('blocks overlapping edits and isolates a late save after switching businesses', async () => {
    signIn({ isAdmin: true });
    let finish = () => {};
    client.setCurrencySettings.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          finish = () => resolve({ registerRateGapPercent: '3' });
        })
    );
    const ui = userEvent.setup();
    renderPage();
    const input = await screen.findByLabelText(label);
    await ui.clear(input);
    await ui.type(input, '3');
    await ui.dblClick(save());
    expect(input).toBeDisabled();
    expect(client.setCurrencySettings).toHaveBeenCalledTimes(1);
    client.getCurrencySettings.mockResolvedValue({ registerRateGapPercent: '8' });
    act(() =>
      useUserStore.setState({
        user: {
          businessId: 2,
          effectiveAccess: {
            ...createEffectiveAccess(undefined, { isOwner: true }),
            businessId: '2',
          },
        },
      })
    );
    expect(await screen.findByDisplayValue('8')).toBeEnabled();
    await act(async () => finish());
    expect(screen.getByLabelText(label)).toHaveValue('8');
    expect(client.getCurrencySettings).toHaveBeenCalledTimes(2);
    client.getCurrencySettings.mockResolvedValue({ registerRateGapPercent: '3' });
    act(() => signIn({ isAdmin: true }));
    expect(await screen.findByDisplayValue('3')).toBeEnabled();
  });
});
