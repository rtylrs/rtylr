import path from 'node:path';
import type { ReactNode } from 'react';
import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { initTestI18nFrom } from '../../../../../../test/i18nTestInstance';
import { createEffectiveAccess } from '../../../../../../test/effectiveAccess';
import { useUserStore } from '../../../../../shared/stores/userStore';

vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));

const client = vi.hoisted(() => ({
  listCurrencies: vi.fn(),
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
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const wrapper = ({ children }: { children: ReactNode }): ReactNode => (
    <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>
  );
  render(<Currencies />, { wrapper });
}

function signIn(options: Parameters<typeof createEffectiveAccess>[1]): void {
  useUserStore.setState({ user: { effectiveAccess: createEffectiveAccess(undefined, options) } });
}

beforeEach(async () => {
  vi.clearAllMocks();
  await initTestI18nFrom(locales, 'en');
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

    const buttons = await screen.findAllByRole('button', { name: 'Override rate' });
    await ui.click(buttons[1]);
    const input = screen.getByLabelText('Rate: how many KWD 1 USD buys');
    await ui.type(input, '0,3075');
    await ui.click(screen.getByRole('button', { name: 'Save' }));

    expect(client.setExchangeRate).toHaveBeenCalledWith({ code: 'KWD', rate: '0.3075' });
  });

  it('refuses a rate the API would refuse without sending it', async () => {
    signIn({ isOwner: true });
    const ui = userEvent.setup();
    renderPage();

    const buttons = await screen.findAllByRole('button', { name: 'Override rate' });
    await ui.click(buttons[1]);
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

    const history = await screen.findAllByRole('button', { name: 'History' });
    await ui.click(history[0]);

    const entry = await screen.findByText('89,500 → 90,000');
    expect(within(entry.closest('li') as HTMLElement).getByText('Override')).toBeInTheDocument();
    expect(client.listExchangeRateChanges).toHaveBeenCalledWith({
      code: 'LBP',
      pageSize: 20,
      beforeId: undefined,
    });
  });

  it('lets a member read the rates but change nothing', async () => {
    signIn({ dashPermissions: ['hub:business:settings:view'] });
    renderPage();

    expect(await screen.findByText('1 USD = 90,000 LBP')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Override rate' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Remove LBP' })).toBeNull();
    expect(screen.queryByLabelText('Add a currency')).toBeNull();
    expect(screen.getByText(/Only people who manage business settings/)).toBeInTheDocument();
  });

  it('lets a member who manages business settings change rates', async () => {
    signIn({ dashPermissions: ['hub:business:settings:manage'] });
    renderPage();

    expect(await screen.findAllByRole('button', { name: 'Override rate' })).toHaveLength(2);
  });
});
