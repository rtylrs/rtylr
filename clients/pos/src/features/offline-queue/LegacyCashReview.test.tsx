import type { ReactNode } from 'react';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { useTerminalContextStore } from '../../shared/stores/terminalContextStore';
import { linkLegacyCashMovement } from './legacyCashLink';
import { signInForClose } from '../close-session/closeTestIdentity';
import { hydratePosBusinessStores } from '../../shared/services/storage/tenantHydration';
import { useCashMovementQueueStore as cash, type QueuedCashMovement } from '../../shared/stores/cashMovementQueueStore';
import { useEmployeeSessionStore as staff } from '../../shared/stores/employeeSessionStore';
import { useOfflineQueueStore } from '../../shared/stores/offlineQueueStore';
import { useUserStore } from '../../shared/stores/userStore';
import { switchLanguage } from '../../test/i18n';
import OfflineQueueScreen from './index';

vi.mock('../../layouts/ScreenLayout', () => ({ default: ({ children }: { children: ReactNode }) => <div>{children}</div> }));

const entry: QueuedCashMovement = {
  id: 'cm_test2026', businessId: '101', locationId: 4, sessionId: 10, userId: '7',
  action: 'paid_out', queuedAt: '2026-12-05T00:00:00Z', retries: 0, status: 'failed',
  payload: { employee_id: 7, branch_id: 4, terminal_id: 2, session_id: 10, amount: 123.457, reason: 'Private reason' },
};
const access = {
  business_id: '101', branch_id: '4', terminal_id: '2', session_id: '10',
  device_user_id: '5', manager_user_id: '9', manager_pos_user_id: '70',
};
const request = vi.fn<typeof fetch>();
const review = () => fireEvent.click(screen.getByRole('button', { name: /Review held entry/ }));
const consent = () => fireEvent.click(screen.getByRole('checkbox'));
const input = (name: string, value: string) => fireEvent.change(screen.getByLabelText(name), { target: { value } });
const details = () => screen.findByText('Private reason');
const hidden = () => expect(screen.queryByText(/Private reason|123\.457|Paper slip/)).toBeNull();

beforeEach(async () => {
  vi.stubGlobal('fetch', request.mockReset().mockRejectedValue(new Error('Offline')));
  await hydratePosBusinessStores('101');
  signInForClose(10, '9', 5);
  const manager = staff.getState().employee;
  if (!manager) throw new Error('Missing manager');
  staff.setState({ employee: { ...manager, role: 'manager' } });
  useUserStore.setState({ isAuthenticated: true });
  useOfflineQueueStore.setState({ online: true, queue: [] });
  cash.setState({ queue: [entry] });
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

it.each(['pending', 'syncing', 'failed'] as const)('hides a %s entry even from its cashier', async status => {
  signInForClose(10, '7', 5);
  cash.setState({ queue: [{ ...entry, status }] });
  render(<OfflineQueueScreen />);
  hidden();
  expect(screen.getByText(/A manager must review/)).toBeTruthy();
  expect(screen.queryByRole('button', { name: /Retry|Send/ })).toBeNull();
  expect(request).not.toHaveBeenCalled();
  request.mockResolvedValueOnce(new Response(null, { status: 403 }));
  review();
  await screen.findByRole('alert');
  hidden();
});

it.each([
  () => Response.json({ ...access, manager_user_id: '8' }),
  () => Response.json({ missing: 'pos:cash:view' }, { status: 403 }),
  () => Response.json({ missing: 'pos:cash:approve' }, { status: 403 }),
])(
  'keeps details hidden after an invalid grant %#', async reply => {
    request.mockResolvedValueOnce(reply());
    render(<OfflineQueueScreen />);
    hidden();
    review();
    await screen.findByRole('alert');
    hidden();
    expect(cash.getState().latest()).toEqual([entry]);
  }
);

it.each(['manager', 'offline', 'focus', 'storage'])('withdraws the form on a change to %s', async change => {
  request.mockResolvedValueOnce(Response.json(access));
  render(<OfflineQueueScreen />);
  review();
  await details();
  input('Evidence', 'Paper slip');
  act(() => {
    if (change === 'manager') signInForClose(10, '8', 5);
    if (change === 'offline') useOfflineQueueStore.setState({ online: false });
    if (change === 'focus') fireEvent(window, new Event('blur'));
    if (change === 'storage') fireEvent(window, new StorageEvent('storage', { key: 'pos-drawer-cash-access:101:2' }));
  });
  hidden();
  expect(screen.queryByRole('checkbox')).toBeNull();
  expect(request).toHaveBeenCalledTimes(1);
});

it('requires evidence and fresh consent and retries only the exact link after a lost response', async () => {
  signInForClose(10, '9', 5);
  request.mockResolvedValueOnce(Response.json(access)).mockRejectedValueOnce(new Error('No answer'));
  render(<OfflineQueueScreen />);
  review();
  await details();
  expect(screen.getByText(/123\.457/)).toBeTruthy();
  const submit = screen.getByRole('button', { name: 'Link existing movement' });
  input('Movement ID', '057');
  input('Currency code', 'KWD');
  input('Evidence', 'Paper slip');
  consent();
  expect(submit).toHaveProperty('disabled', true);
  input('Movement ID', '57');
  expect(submit).toHaveProperty('disabled', true);
  consent();
  fireEvent.click(submit);
  fireEvent.click(submit);
  await screen.findByText(/No confirmation/);
  hidden();
  expect(request).toHaveBeenCalledTimes(2);
  request.mockResolvedValueOnce(Response.json(access))
    .mockResolvedValueOnce(Response.json({ queue_id: entry.id, movement_id: '57', duplicate: true }));
  review();
  await details();
  expect(screen.getByLabelText('Evidence')).toHaveProperty('readOnly', true);
  expect(screen.getByLabelText('Movement ID')).toHaveProperty('readOnly', true);
  expect(screen.getByLabelText('Currency code')).toHaveProperty('readOnly', true);
  consent();
  fireEvent.click(screen.getByRole('button', { name: 'Retry exact link' }));
  await waitFor(() => expect(cash.getState().latest()).toEqual([]));
  expect(request).toHaveBeenCalledTimes(4);
  const links = request.mock.calls.filter(([url]) => String(url).endsWith('/legacy-links'));
  expect(links).toHaveLength(2);
  expect(links[1][1]?.body).toBe(links[0][1]?.body);
  expect(JSON.parse(String(links[0][1]?.body))).toMatchObject({
    movement_id: '57', currency: 'KWD', evidence: 'Paper slip', amount: '123.457',
    session_id: '10', terminal_id: '2', branch_id: '4', type: 'cash_out',
  });
});

it.each([['ar', 'مراجعة الحركة المعلّقة'], ['fr', 'Vérifier le mouvement en attente']] as const)(
  'renders manager review in %s', async (language, button) => {
    await switchLanguage(language);
    request.mockResolvedValueOnce(Response.json(access));
    render(<OfflineQueueScreen />);
    fireEvent.click(screen.getByRole('button', { name: new RegExp(button) }));
    await details();
    expect(screen.getByText(language === 'ar' ? /صرف نقدي/ : /sortie de caisse/)).toBeTruthy();
    expect(screen.getByRole('checkbox')).toBeTruthy();
    expect(screen.queryByText(/offlineQueue\./)).toBeNull();
  }
);

it('checks a saved link after a till is replaced without revealing any details or repeating the write', async () => {
  expect(await linkLegacyCashMovement(entry, {
    movementId: '57', currency: 'KWD', evidence: 'Paper slip',
  })).toBe('uncertain');
  useTerminalContextStore.getState().setTerminalContext(4, 8, '101');
  render(<OfflineQueueScreen />);
  hidden();
  expect(screen.queryByRole('button', { name: /Review held entry/ })).toBeNull();
  expect(request).toHaveBeenCalledTimes(1);
  const check = screen.getByRole('button', { name: /Check saved link/ });
  request.mockResolvedValueOnce(new Response(null, { status: 403 }));
  fireEvent.click(check);
  fireEvent.click(check);
  await screen.findByRole('alert');
  hidden();
  expect(screen.queryByRole('textbox')).toBeNull();
  expect(request).toHaveBeenCalledTimes(2);
  expect(cash.getState().latest()).toHaveLength(1);
  request.mockResolvedValueOnce(Response.json({ queue_id: entry.id, movement_id: '57', duplicate: true }));
  fireEvent.click(check);
  await waitFor(() => expect(cash.getState().latest()).toHaveLength(0));
  expect(request).toHaveBeenCalledTimes(3);
  expect(request.mock.calls.slice(1).every(([url]) => String(url).endsWith('/legacy-links/confirm'))).toBe(true);
  hidden();
});

it.each([['ar', 'التحقّق من الربط المحفوظ'], ['fr', 'Vérifier le lien enregistré']] as const)(
  'offers only a neutral confirmation to the original manager in %s',
  async (language, label) => {
    expect(await linkLegacyCashMovement(entry, {
      movementId: '57', currency: 'KWD', evidence: 'Paper slip',
    })).toBe('uncertain');
    useTerminalContextStore.getState().setTerminalContext(4, 8, '101');
    await switchLanguage(language);
    render(<OfflineQueueScreen />);
    expect(screen.getByRole('button', { name: new RegExp(label) })).toBeTruthy();
    hidden();
    act(() => signInForClose(10, '8', 5));
    expect(screen.queryByRole('button', { name: new RegExp(label) })).toBeNull();
    hidden();
    expect(request).toHaveBeenCalledTimes(1);
  }
);
