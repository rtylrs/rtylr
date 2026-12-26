import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createEffectiveAccess } from '../../../../../test/effectiveAccess';
import { useUserStore } from '../../../../shared/stores/userStore';
import { initTestI18n } from '../../shared/testUtils/i18nTestSetup';
import RegisterHistory from './RegisterHistory';

const { listAudit, download } = vi.hoisted(() => ({ listAudit: vi.fn(), download: vi.fn() }));
vi.mock('@voxire/api', () => ({ createOneKitClient: () => ({ listAudit }) }));
vi.mock('../../../../shared/lib/download', () => ({ downloadTextFile: download }));

initTestI18n();
const props = { from: '2026-01-01', to: '2026-01-02', timezone: 'UTC', locations: [] };
const event = { id: '7', branchId: '2', businessId: '1', action: 'register.open' };
const result = { scope: 'location', logs: [event] };

function show(locationId: string) {
  const client = new QueryClient();
  const panel = (id: string) => (
    <QueryClientProvider client={client}>
      <RegisterHistory {...props} locationId={id} />
    </QueryClientProvider>
  );
  const view = render(panel(locationId));
  return (id: string) => view.rerender(panel(id));
}

const open = () => fireEvent.click(screen.getByRole('button', { name: /Register history/ }));
const exportCsv = () => fireEvent.click(screen.getByRole('button', { name: /Export all/ }));

describe('Register history isolation', () => {
  beforeEach(() => {
    vi.resetAllMocks();
    const effectiveAccess = createEffectiveAccess('pos', { permissions: ['pos:history:view'] });
    effectiveAccess.apps[0].permissionScopes['pos:history:view'] = [
      { scopeType: 'pos_location', scopeId: '2' },
    ];
    useUserStore.setState({ user: { id: 10, businessId: 1, effectiveAccess } });
  });
  afterEach(() => {
    cleanup();
    useUserStore.setState({ user: null });
  });

  it.each(['', '3'])('does not fetch or offer export outside the grant (%s)', (id) => {
    show(id);
    open();
    expect(screen.getByText(/Select a location/)).toBeVisible();
    expect(screen.queryByText(/Export all/)).toBeNull();
    expect(listAudit).not.toHaveBeenCalled();
  });

  it('does not give a cashier access to the Portal history export', () => {
    const effectiveAccess = createEffectiveAccess('pos', { permissions: ['pos:register:use'] });
    useUserStore.setState({ user: { id: 10, businessId: 1, effectiveAccess } });
    show('2');
    expect(screen.queryByText(/Register history/)).toBeNull();
    expect(listAudit).not.toHaveBeenCalled();
  });

  it.each([
    { ...result, scope: 'business' },
    { ...result, logs: [{ ...event, branchId: '3' }] },
    { ...result, logs: [{ ...event, businessId: '4' }] },
  ])('rejects mismatched export pages without downloading partial data', async (wrongPage) => {
    listAudit.mockResolvedValueOnce(result)
      .mockResolvedValueOnce({ ...result, nextCursor: 'next' })
      .mockResolvedValueOnce(wrongPage);
    show('2');
    open();
    await screen.findByText('register.open');
    exportCsv();
    expect(await screen.findByRole('alert')).toHaveTextContent(/export the full history/);
    expect(listAudit).toHaveBeenLastCalledWith(expect.objectContaining({
      locationId: '2', cursor: 'next',
    }));
    expect(download).not.toHaveBeenCalled();
  });

  it.each(['location', 'account'])('drops a pending export on %s change', async (change) => {
    let finish!: (value: typeof result) => void;
    const pending = new Promise<typeof result>((resolve) => { finish = resolve; });
    listAudit.mockResolvedValueOnce(result).mockReturnValueOnce(pending);
    const select = show('2');
    open();
    await screen.findByText('register.open');
    exportCsv();
    if (change === 'location') select('3');
    else act(() => { useUserStore.setState({ user: null }); });
    await act(async () => { finish(result); await pending; });
    expect(screen.queryByText('register.open')).toBeNull();
    expect(download).not.toHaveBeenCalled();
  });
});
