import { useState } from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { createEffectiveAccess } from '../../../../../test/effectiveAccess';
import { useUserStore } from '../../../../shared/stores/userStore';
import { initTestI18n } from '../testing/i18n';
import { FINANCE_SETTINGS_DEFAULTS, useSettings } from '../lib/settings';

const client = vi.hoisted(() => ({
  getFinanceSettings: vi.fn(),
  updateFinanceSettings: vi.fn(),
}));
vi.mock('../lib/clients', () => ({ financeSettingsClient: client }));

import FinanceSettingsGate from './FinanceSettingsGate';

/** Reads the settings once, as a new invoice does when it opens. */
function FirstRead() {
  const [first] = useState(() => {
    const { currency, invoicePrefix } = useSettings.getState();
    return `${currency} ${invoicePrefix}`;
  });
  return <p>opened with {first}</p>;
}

function renderGate(): void {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={queryClient}>
      <FinanceSettingsGate>
        <FirstRead />
      </FinanceSettingsGate>
    </QueryClientProvider>
  );
}

beforeEach(async () => {
  vi.clearAllMocks();
  await initTestI18n('fr');
  useSettings.setState({ ...FINANCE_SETTINGS_DEFAULTS, loadedFor: null });
  useUserStore.setState({
    user: { businessId: 3, effectiveAccess: createEffectiveAccess('finance', { isOwner: true }) },
  });
});

describe('Finance pages and the business settings', () => {
  it('open only once the business settings are in', async () => {
    client.getFinanceSettings.mockResolvedValue({
      companyName: 'Two Shots Coffee',
      billingEmail: '',
      brandColor: '#10b981',
      invoicePrefix: 'TS',
      invoiceNotes: '',
      currency: 'LBP',
      defaultTaxRate: 11,
      saved: true,
    });
    renderGate();

    expect(await screen.findByText('opened with LBP TS')).toBeInTheDocument();
  });

  it('stay closed, under a translated error, while the settings cannot load', async () => {
    client.getFinanceSettings.mockRejectedValue(new Error('offline'));
    renderGate();

    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent('Impossible de charger les paramètres Finance');
    expect(screen.queryByText(/opened with/)).not.toBeInTheDocument();

    client.getFinanceSettings.mockResolvedValue({
      companyName: 'Two Shots Coffee',
      billingEmail: '',
      brandColor: '#10b981',
      invoicePrefix: 'TS',
      invoiceNotes: '',
      currency: 'KWD',
      defaultTaxRate: 11,
      saved: true,
    });
    fireEvent.click(alert.querySelector('button')!);

    expect(await screen.findByText('opened with KWD TS')).toBeInTheDocument();
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
  });
});
