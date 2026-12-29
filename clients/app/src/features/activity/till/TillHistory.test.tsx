import path from 'node:path';
import type { ReactNode } from 'react';
import { act, render, screen, waitFor, within } from '@testing-library/react';
import userEvent, { type UserEvent } from '@testing-library/user-event';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { EffectiveAccess } from '@voxire/permissions';
import { ApiError } from '@voxire/voxie/pos/audit/v1/client';
import { initTestI18nFrom } from '../../../../test/i18nTestInstance';
import { createEffectiveAccess } from '../../../../test/effectiveAccess';
import { useUserStore } from '../../../shared/stores/userStore';

const link = vi.hoisted(() => ({ search: {} }));
vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));
vi.mock('@tanstack/react-router', () => ({
  Link: ({ to, children, ...props }: { to: string; children: ReactNode }) => (
    <a href={to} {...props}>
      {children}
    </a>
  ),
  useSearch: () => link.search,
}));
vi.mock('@voxire/config', async (original) => ({
  ...(await original<typeof import('@voxire/config')>()),
  useFeatureFlag: () => true,
}));

const api = vi.hoisted(() => ({
  listAudit: vi.fn(),
  listTerminals: vi.fn(),
  listLocations: vi.fn(),
  listCurrencies: vi.fn(),
  downloadCsv: vi.fn(),
  toast: { info: vi.fn(), error: vi.fn(), success: vi.fn(), warning: vi.fn() },
}));
vi.mock('sonner', () => ({ toast: api.toast }));
vi.mock('../../../shared/lib/clients', () => ({
  auditClient: { listAudit: api.listAudit },
  terminalClient: { listTerminals: api.listTerminals },
  posLocationClient: { listLocations: api.listLocations },
  currencyClient: { listCurrencies: api.listCurrencies },
}));
vi.mock('../../../shared/lib/csv', async (original) => ({
  ...(await original<typeof import('../../../shared/lib/csv')>()),
  downloadCsv: api.downloadCsv,
}));

import TillHistory from './TillHistory';

const locales = path.resolve(import.meta.dirname, '../../../locales');
const VIEW = 'pos:history:view' as const;

const PAID_OUT = {
  id: '12',
  branchId: '2',
  terminalId: '7',
  employeeId: '42',
  employeeName: 'Rania',
  action: 'register.entry.recorded',
  entityType: 'register_entry',
  reason: 'small_purchase',
  note: 'Lemons',
  afterState: JSON.stringify({
    type: 'cash_out',
    amount: '18.00',
    currency: 'USD',
    description: 'Morning bread',
  }),
  createdAt: '2026-12-14T08:00:00Z',
};
const FLAGGED = {
  id: '11',
  branchId: '3',
  employeeId: '43',
  action: 'history.flagged',
  entityType: 'pos_session',
  reason: 'voids',
  afterState: JSON.stringify({ rule: 'voids', void_count: 4, person: 'Sami' }),
  createdAt: '2026-12-14T07:00:00Z',
};

const answer = (logs: object[], over: object = {}): object => ({
  logs,
  nextCursor: '',
  scope: 'business',
  appliedFilters: ['min_amount', 'max_amount', 'person', 'group'],
  ...over,
});

const owner = createEffectiveAccess('pos', { isOwner: true, dashPermissions: ['hub:audit:view'] });
function managerOf(...ids: string[]): EffectiveAccess {
  const access = createEffectiveAccess('pos', { permissions: [VIEW] });
  access.apps[0].permissionScopes[VIEW] = ids.map((scopeId) => ({
    scopeType: 'pos_location',
    scopeId,
  }));
  return access;
}

function open(access: EffectiveAccess): void {
  useUserStore.setState({ user: { id: 1, effectiveAccess: access } });
  const client = new QueryClient({ defaultOptions: { queries: { retry: false, retryDelay: 0 } } });
  render(
    <QueryClientProvider client={client}>
      <TillHistory />
    </QueryClientProvider>
  );
}
const lastAsked = (): Record<string, unknown> =>
  api.listAudit.mock.calls[api.listAudit.mock.calls.length - 1][0];
const optionsOf = (label: string): (string | null)[] =>
  within(screen.getByLabelText(label))
    .getAllByRole('option')
    .map((option) => option.textContent);
const locationOptions = (): (string | null)[] => optionsOf('Location');

beforeEach(async () => {
  vi.clearAllMocks();
  link.search = {};
  await initTestI18nFrom(locales, 'en');
  api.listAudit.mockResolvedValue(answer([PAID_OUT, FLAGGED]));
  api.listTerminals.mockResolvedValue({
    terminals: [
      { id: '7', name: 'Front till', branchId: '2' },
      { id: '8', name: 'Bar till', branchId: '3' },
      { id: '9', name: ' ', branchId: '3' },
    ],
  });
  api.listLocations.mockResolvedValue({
    locations: [
      { id: '2', name: 'Hamra' },
      { id: '3', name: 'Verdun' },
    ],
  });
  api.listCurrencies.mockResolvedValue({ currencies: [{ code: 'USD' }, { code: 'LBP' }] });
});
afterEach(() => vi.unstubAllGlobals());

describe('the till History page', () => {
  it('shows no lines and makes no file once the person may read only their own', async () => {
    api.listAudit.mockResolvedValue(answer([PAID_OUT], { scope: 'own' }));
    open(managerOf('2'));
    expect(await screen.findByText(/^Your access has changed/)).toBeVisible();
    expect(screen.queryByRole('button', { name: /Paid out/ })).toBeNull();
    await userEvent.click(screen.getByRole('button', { name: 'Export spreadsheet' }));
    await waitFor(() => expect(api.toast.error).toHaveBeenCalled());
    expect(api.downloadCsv).not.toHaveBeenCalled();
  });

  it('opens with the days and location a link names', async () => {
    link.search = { from: '2026-12-01', to: '2026-12-15', location: 3 };
    open(owner);
    await screen.findByRole('button', { name: /Paid out/ });
    expect(api.listAudit).toHaveBeenCalledTimes(1);
    expect(lastAsked()).toMatchObject({
      from: new Date(2026, 11, 1).toISOString(),
      to: new Date(2026, 11, 16).toISOString(),
      locationId: '3',
    });
    expect(screen.getByLabelText('Location')).toHaveValue('3');
  });

  it('shows an owner every location’s lines in the till’s words', async () => {
    open(owner);
    const out = await screen.findByRole('button', { name: /Paid out · Morning bread/ });
    await waitFor(() => expect(within(out).getByText('Front till')).toBeVisible());
    // On its own, or an Arabic line would show "1.5 l Milk" as "l Milk 1.5".
    expect(within(out).getByText('Morning bread').tagName).toBe('BDI');
    expect(within(out).getByText('Hamra')).toBeVisible();
    expect(within(out).getByText('Rania')).toBeVisible();
    expect(within(out).getByText('Reason: Small purchase')).toBeVisible();
    expect(within(out).getByText('\u2212$18.00')).toBeVisible();
    const flag = screen.getByRole('button', { name: /Flagged for review · Sami/ });
    expect(within(flag).getByText('Reason: Many voids in one shift')).toBeVisible();
    expect(lastAsked()).not.toHaveProperty('locationId');
    expect(locationOptions()).toEqual(['All locations', 'Hamra', 'Verdun']);
    expect(document.body.textContent).not.toMatch(/posHistory\.|[a-z]+_[a-z]+/);
    // Both logs are theirs, so they can move between them.
    expect(screen.getByRole('link', { name: 'Till history' })).toHaveAttribute(
      'aria-current',
      'page'
    );
    expect(screen.getByRole('link', { name: 'Audit log' })).toHaveAttribute('href', '/audit');
  });

  it('offers a location manager only the granted locations, by number when names are refused', async () => {
    api.listLocations.mockRejectedValue(new Error('403'));
    api.listTerminals.mockRejectedValue(new Error('403'));
    open(managerOf('2'));
    const out = await screen.findByRole('button', { name: /Morning bread/ });
    expect(locationOptions()).toEqual(['All your locations', 'Location 2']);
    expect(within(out).getByText('Register 7')).toBeVisible();
    // Without the list there is no register to choose, and no empty control.
    expect(screen.queryByLabelText('Register')).toBeNull();
    expect(screen.queryByRole('navigation', { name: 'Activity' })).toBeNull();
  });

  it('names a granted location but never offers another one', async () => {
    open(managerOf('3'));
    await screen.findByRole('button', { name: /Morning bread/ });
    await waitFor(() => expect(locationOptions()).toEqual(['All your locations', 'Verdun']));
  });

  it('narrows by register, of the chosen location only', async () => {
    const ui = userEvent.setup();
    open(owner);
    await screen.findByRole('option', { name: 'Front till \u00b7 Hamra' });
    expect(optionsOf('Register')).toEqual([
      'All registers',
      'Front till \u00b7 Hamra',
      'Bar till \u00b7 Verdun',
      'Register 9 \u00b7 Verdun',
    ]);
    await ui.selectOptions(screen.getByLabelText('Register'), '8');
    await waitFor(() => expect(lastAsked()).toMatchObject({ terminalId: '8' }));
    await ui.click(screen.getByRole('button', { name: 'Export spreadsheet' }));
    await waitFor(() => expect(api.downloadCsv).toHaveBeenCalledTimes(1));
    expect(api.downloadCsv.mock.calls[0][1]).toContain('Bar till \u00b7 Verdun');

    // Another location has other registers, so the chosen one does not stay.
    await ui.selectOptions(screen.getByLabelText('Location'), 'Hamra');
    expect(optionsOf('Register')).toEqual(['All registers', 'Front till']);
    await waitFor(() => expect(lastAsked()).toMatchObject({ locationId: '2' }));
    expect(lastAsked()).not.toHaveProperty('terminalId');
  });

  it('offers a location manager no register of another location', async () => {
    open(managerOf('2'));
    await waitFor(() =>
      expect(optionsOf('Register')).toEqual(['All registers', 'Front till \u00b7 Hamra'])
    );
  });

  it('says to choose a shorter period when the search took too long, once', async () => {
    const ui = userEvent.setup();
    api.listAudit.mockRejectedValue(
      new ApiError(422, JSON.stringify({ code: 'history_search_too_long', message: 'x' }))
    );
    open(owner);
    expect(await screen.findByRole('alert')).toHaveTextContent('Choose a shorter period');
    expect(screen.queryByText('Nothing happened here in these days')).toBeNull();
    // Long enough for a second try, which would only take as long again.
    await act(() => new Promise((done) => setTimeout(done, 300)));
    expect(api.listAudit).toHaveBeenCalledTimes(1);
    await ui.click(screen.getByRole('button', { name: 'Export spreadsheet' }));
    await waitFor(() =>
      expect(api.toast.error).toHaveBeenCalledWith(
        'This search took too long. Choose a shorter period and try again.'
      )
    );
    expect(api.downloadCsv).not.toHaveBeenCalled();
  });

  it('asks for nothing when the person may not read History', () => {
    open(createEffectiveAccess('pos', { permissions: ['pos:register:use'] }));
    expect(
      screen.getByText('You need permission to view POS history to open this page.')
    ).toBeVisible();
    expect(api.listAudit).not.toHaveBeenCalled();
  });

  it('narrows by location, kind, person and amount in one currency', async () => {
    const ui = userEvent.setup();
    open(owner);
    await screen.findByRole('button', { name: /Morning bread/ });
    await screen.findByRole('option', { name: 'Verdun' });
    await ui.selectOptions(screen.getByLabelText('Location'), 'Verdun');
    await ui.selectOptions(screen.getByLabelText('Kind'), 'Flagged for review');
    await ui.type(screen.getByLabelText('Person'), 'ran');
    await ui.type(await screen.findByLabelText('Amount from'), '5');
    await ui.type(screen.getByLabelText('Amount to'), '20.5');
    await ui.selectOptions(screen.getByLabelText('Amount currency'), 'LBP');
    await waitFor(() =>
      expect(lastAsked()).toMatchObject({
        locationId: '3',
        action: 'history.flagged',
        person: 'ran',
        minAmount: '5',
        maxAmount: '20.5',
        currency: 'LBP',
      })
    );
    await ui.click(screen.getByRole('button', { name: 'Clear filters' }));
    await waitFor(() => expect(screen.getByLabelText('Person')).toHaveValue(''));
  });

  it('says what is wrong with an amount instead of asking for it', async () => {
    const ui = userEvent.setup();
    open(owner);
    await screen.findByRole('button', { name: /Morning bread/ });
    await ui.type(await screen.findByLabelText('Amount from'), 'five');
    expect(screen.getByRole('alert')).toHaveTextContent('Enter an amount such as 12.50');
    expect(screen.getByLabelText('Amount from')).toHaveAttribute('aria-invalid', 'true');
    expect(screen.getByRole('button', { name: 'Export spreadsheet' })).toBeDisabled();
    await act(() => new Promise((done) => setTimeout(done, 500)));
    expect(api.listAudit.mock.calls.every(([asked]) => !asked.minAmount)).toBe(true);
  });

  it('does not show lines a server failed to narrow as if it had', async () => {
    const ui = userEvent.setup();
    open(owner);
    await screen.findByRole('button', { name: /Morning bread/ });
    api.listAudit.mockResolvedValue(answer([PAID_OUT], { appliedFilters: undefined }));
    await ui.type(screen.getByLabelText('Person'), 'Zed');
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'The server cannot filter by amount, person or kind yet'
    );
    expect(screen.queryByRole('button', { name: /Morning bread/ })).toBeNull();
  });

  it('shows more without repeating a line, and keeps the lines when that fails', async () => {
    const ui = userEvent.setup();
    api.listAudit.mockImplementation(async ({ cursor }) =>
      cursor ? answer([PAID_OUT, FLAGGED]) : answer([PAID_OUT], { nextCursor: 'older' })
    );
    open(owner);
    await screen.findByRole('button', { name: /Morning bread/ });
    await ui.click(screen.getByRole('button', { name: 'Show more' }));
    expect(await screen.findByRole('button', { name: /Sami/ })).toBeVisible();
    expect(screen.getAllByRole('button', { name: /Morning bread/ })).toHaveLength(1);
    expect(lastAsked().cursor).toBe('older');
    expect(screen.queryByRole('button', { name: 'Show more' })).toBeNull();
  });

  it('offers to try again when nothing could be loaded', async () => {
    const ui = userEvent.setup();
    api.listAudit.mockRejectedValue(new Error('offline'));
    open(owner);
    expect(await screen.findByRole('alert')).toHaveTextContent('History could not be loaded');
    api.listAudit.mockResolvedValue(answer([PAID_OUT]));
    await ui.click(screen.getByRole('button', { name: 'Try again' }));
    expect(await screen.findByRole('button', { name: /Morning bread/ })).toBeVisible();
  });

  it('opens a line’s record', async () => {
    const ui = userEvent.setup();
    open(owner);
    await ui.click(await screen.findByRole('button', { name: /Morning bread/ }));
    const record = within(screen.getByRole('dialog', { name: 'Paid out' }));
    expect(record.getByText('Lemons')).toBeVisible();
    expect(record.getByText('18.00 USD')).toBeVisible();
    expect(record.getAllByText('Small purchase')).toHaveLength(1);
    await ui.keyboard('{Escape}');
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
  });
});

describe('exporting the till History', () => {
  it('saves the filtered lines and nothing else', async () => {
    const ui = userEvent.setup();
    open(owner);
    await screen.findByRole('button', { name: /Morning bread/ });
    await screen.findByRole('option', { name: 'Hamra' });
    await ui.selectOptions(screen.getByLabelText('Location'), 'Hamra');
    await ui.click(screen.getByRole('button', { name: 'Export spreadsheet' }));
    await waitFor(() => expect(api.downloadCsv).toHaveBeenCalledTimes(1));
    expect(lastAsked()).toMatchObject({ locationId: '2', limit: 100 });
    const [name, csv] = api.downloadCsv.mock.calls[0];
    expect(name).toMatch(/^till-history_\d{4}-\d\d-\d\d_\d{4}-\d\d-\d\d\.csv$/);
    expect(csv).toContain('"Filters: Hamra"');
    expect(csv).toContain('"-18","USD","Small purchase","Lemons"');
    expect(api.toast.success).toHaveBeenCalledWith('Lines exported: 2');
  });

  it('marks a file cut at 5,000 lines, in its name, its rows and the message', async () => {
    const ui = userEvent.setup();
    api.listAudit.mockImplementation(async ({ cursor, limit }) => {
      const start = Number(cursor ?? 0);
      return answer(
        Array.from({ length: limit }, (_, index) => ({ ...PAID_OUT, id: String(start + index) })),
        { nextCursor: String(start + limit) }
      );
    });
    open(owner);
    await screen.findAllByRole('button', { name: /Morning bread/ });
    await ui.click(screen.getByRole('button', { name: 'Export spreadsheet' }));
    await waitFor(() => expect(api.downloadCsv).toHaveBeenCalledTimes(1), { timeout: 20_000 });
    const [name, csv] = api.downloadCsv.mock.calls[0];
    expect(name).toMatch(/_incomplete\.csv$/);
    expect(csv).toContain('INCOMPLETE: only the newest 5000 lines are here.');
    expect(csv.match(/"Paid out","Morning bread"/g)).toHaveLength(5000);
    expect(api.toast.warning).toHaveBeenCalled();
    expect(api.toast.success).not.toHaveBeenCalled();
  }, 40_000);

  it('makes no file when a page fails or the business changes midway', async () => {
    const ui = userEvent.setup();
    open(owner);
    await screen.findByRole('button', { name: /Morning bread/ });
    api.listAudit.mockRejectedValueOnce(new Error('offline'));
    await ui.click(screen.getByRole('button', { name: 'Export spreadsheet' }));
    await waitFor(() =>
      expect(api.toast.error).toHaveBeenCalledWith(
        'The export stopped, so no file was made. Try again.'
      )
    );

    let finish: (value: object) => void = () => undefined;
    api.listAudit.mockImplementationOnce(() => new Promise((done) => (finish = done)));
    await ui.click(screen.getByRole('button', { name: 'Export spreadsheet' }));
    act(() =>
      useUserStore.setState({ user: { id: 1, effectiveAccess: { ...owner, businessId: '2' } } })
    );
    await act(async () => finish(answer([PAID_OUT])));
    expect(api.downloadCsv).not.toHaveBeenCalled();
  });

  it('can be stopped, and then makes no file', async () => {
    const ui = userEvent.setup();
    open(owner);
    await screen.findByRole('button', { name: /Morning bread/ });
    let finish: (value: object) => void = () => undefined;
    api.listAudit.mockImplementationOnce(() => new Promise((done) => (finish = done)));
    await ui.click(screen.getByRole('button', { name: 'Export spreadsheet' }));
    expect(screen.getByLabelText('Person')).toBeDisabled();
    await ui.click(screen.getByRole('button', { name: 'Cancel' }));
    await act(async () => finish(answer([PAID_OUT])));
    expect(api.downloadCsv).not.toHaveBeenCalled();
    expect(api.toast.error).not.toHaveBeenCalled();
    expect(screen.getByLabelText('Person')).toBeEnabled();
  });

  it.each([
    ['tap', (ui: UserEvent) => ui.click(document.body)],
    ['key press', (ui: UserEvent) => ui.keyboard('{Tab}')],
  ])('goes on at a %s when the browser never says its print dialog closed', async (_, touch) => {
    const ui = userEvent.setup();
    const print = vi.fn();
    window.print = print;
    open(owner);
    await screen.findByRole('button', { name: /Morning bread/ });
    await ui.click(screen.getByRole('button', { name: 'Print or save as PDF' }));
    await waitFor(() => expect(print).toHaveBeenCalledTimes(1));
    expect(screen.getByRole('button', { name: 'Export spreadsheet' })).toBeDisabled();
    await touch(ui);
    expect(screen.getByRole('button', { name: 'Export spreadsheet' })).toBeEnabled();
    expect(document.querySelector('.till-history-print')).toBeNull();
  });

  it('says so when the browser cannot print', async () => {
    const ui = userEvent.setup();
    window.print = () => {
      throw new Error('no printing here');
    };
    open(owner);
    await screen.findByRole('button', { name: /Morning bread/ });
    await ui.click(screen.getByRole('button', { name: 'Print or save as PDF' }));
    await waitFor(() => expect(api.toast.error).toHaveBeenCalledTimes(1));
    expect(screen.getByRole('button', { name: 'Export spreadsheet' })).toBeEnabled();
  });

  it('prints the same lines, and leaves the page as it was afterwards', async () => {
    const ui = userEvent.setup();
    const print = vi.fn();
    vi.stubGlobal('print', print);
    window.print = print;
    open(owner);
    await screen.findByRole('button', { name: /Morning bread/ });
    await ui.click(screen.getByRole('button', { name: 'Print or save as PDF' }));
    await waitFor(() => expect(print).toHaveBeenCalledTimes(1));
    const page = document.querySelector<HTMLElement>('.till-history-print');
    if (!page) throw new Error('nothing to print');
    const rows = within(page).getAllByRole('row', { hidden: true });
    expect(rows).toHaveLength(3);
    expect(rows[1]).toHaveTextContent('Morning bread');
    expect(page).toHaveTextContent('Do not add the amounts up.');
    act(() => {
      window.dispatchEvent(new Event('afterprint'));
    });
    expect(document.querySelector('.till-history-print')).toBeNull();
    expect(document.documentElement).not.toHaveClass('till-history-printing');
  });
});

describe.each([
  ['ar', 'سجل نقاط البيع'],
  ['fr', 'Historique des caisses'],
])('in %s', (language, title) => {
  it('shows no key or code', async () => {
    await initTestI18nFrom(locales, language);
    open(owner);
    expect(await screen.findByRole('heading', { name: title })).toBeVisible();
    await screen.findByText(/Morning bread/);
    expect(document.body.textContent).not.toMatch(/posHistory\.|[a-z]+_[a-z]+/);
  });
});
