import type { ReactNode } from 'react';
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { createEffectiveAccess } from '../../../../../test/effectiveAccess';
import { useUserStore } from '../../../../shared/stores/userStore';
import { initTestI18n } from '../../shared/testing/i18n';
import { useSettings } from '../../shared/lib/settings';

const client = vi.hoisted(() => ({
  getFinanceSettings: vi.fn(),
  updateFinanceSettings: vi.fn(),
}));
vi.mock('../../shared/lib/clients', () => ({ financeSettingsClient: client }));
vi.mock('@tanstack/react-router', () => ({
  Link: ({ children, to }: { children: ReactNode; to: string }) => <a href={to}>{children}</a>,
}));
vi.mock('sonner', () => ({ toast: { success: vi.fn(), error: vi.fn() } }));

import FinanceSettings from './Settings';

const SERVER = {
  companyName: 'Two Shots Coffee',
  billingEmail: '',
  brandColor: '#10b981',
  invoicePrefix: 'INV',
  invoiceNotes: '',
  currency: 'LBP',
  defaultTaxRate: 11,
  saved: false,
};

function signIn(options: Parameters<typeof createEffectiveAccess>[1]): void {
  useUserStore.setState({
    user: { businessId: 1, effectiveAccess: createEffectiveAccess('finance', options) },
  });
}

function renderPage(): void {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={queryClient}>
      <FinanceSettings />
    </QueryClientProvider>
  );
}

beforeEach(async () => {
  vi.clearAllMocks();
  localStorage.clear();
  await initTestI18n('en');
  client.getFinanceSettings.mockResolvedValue(SERVER);
});

describe('Finance settings', () => {
  it('loads the business settings from the server and hands them to every Finance page', async () => {
    signIn({ isOwner: true });
    renderPage();

    expect(await screen.findByLabelText('Company name')).toHaveValue('Two Shots Coffee');
    expect(screen.getByText('LBP')).toBeInTheDocument();
    expect(screen.getByText('11%')).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'Manage tax rates' })).toHaveAttribute(
      'href',
      '/finance/tax'
    );
    expect(screen.getByRole('button', { name: 'Save' })).toBeDisabled();
    expect(screen.queryByText(/saved in this browser/i)).not.toBeInTheDocument();
    await waitFor(() => expect(useSettings.getState().currency).toBe('LBP'));
    expect(useSettings.getState().defaultTaxRate).toBe(11);
  });

  it('saves changes to the server for a member allowed to manage Finance settings', async () => {
    signIn({ permissions: ['finance:settings:manage'] });
    client.updateFinanceSettings.mockResolvedValue({
      ...SERVER,
      invoicePrefix: 'TS',
      billingEmail: 'billing@example.com',
      saved: true,
    });
    renderPage();
    const user = userEvent.setup();

    const prefix = await screen.findByLabelText('Invoice prefix');
    const year = new Date().getFullYear();
    expect(prefix).toHaveAccessibleDescription(
      `New invoices are numbered INV-${year}-0001, including those from quotes and the POS. A new prefix starts its own count.`
    );
    await user.clear(prefix);
    await user.type(prefix, 'TS');
    expect(prefix).toHaveAccessibleDescription(expect.stringContaining(`TS-${year}-0001`));
    await user.type(screen.getByLabelText('Billing email'), 'billing@example.com');
    await user.click(screen.getByRole('button', { name: 'Save' }));

    await waitFor(() =>
      expect(client.updateFinanceSettings).toHaveBeenCalledWith({
        companyName: 'Two Shots Coffee',
        billingEmail: 'billing@example.com',
        brandColor: '#10b981',
        invoicePrefix: 'TS',
        invoiceNotes: '',
      })
    );
    await waitFor(() => expect(useSettings.getState().invoicePrefix).toBe('TS'));
    expect(screen.queryByText('Manage tax rates')).not.toBeInTheDocument();
  });

  it('shows a translated error when the server refuses the save', async () => {
    await initTestI18n('ar');
    signIn({ isAdmin: true });
    client.updateFinanceSettings.mockRejectedValue(new Error('500'));
    renderPage();
    const user = userEvent.setup();

    await user.type(await screen.findByLabelText('اسم الشركة'), ' SAL');
    await user.click(screen.getByRole('button', { name: 'حفظ' }));

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'تعذّر حفظ إعدادات المالية. تحقّق من اتصالك وحاول مرة أخرى.'
    );
  });

  it('says what is wrong before saving a value the server would refuse', async () => {
    signIn({ isOwner: true });
    renderPage();
    const user = userEvent.setup();

    const prefix = await screen.findByLabelText('Invoice prefix');
    await user.clear(prefix);
    await user.type(prefix, 'INV 2026');
    await user.type(screen.getByLabelText('Billing email'), 'billing');

    expect(screen.getByText(/Use up to 16 letters/)).toBeInTheDocument();
    expect(screen.getByText(/Enter a valid email address/)).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Save' })).toBeDisabled();
    expect(client.updateFinanceSettings).not.toHaveBeenCalled();
  });

  it('shows a Finance member the settings without anything to change', async () => {
    signIn({ permissions: ['finance:invoices:view'] });
    renderPage();

    expect(await screen.findByLabelText('Company name')).toBeDisabled();
    expect(screen.getByLabelText('Invoice prefix')).toBeDisabled();
    expect(screen.queryByRole('button', { name: 'Save' })).not.toBeInTheDocument();
    expect(screen.getByText(/Only owners, admins/)).toBeInTheDocument();
  });

  it('says the settings could not load instead of showing defaults', async () => {
    signIn({ isOwner: true });
    client.getFinanceSettings.mockRejectedValue(new Error('offline'));
    renderPage();

    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Finance settings could not be loaded'
    );
    expect(screen.queryByLabelText('Company name')).not.toBeInTheDocument();
  });
});
