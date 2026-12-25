import path from 'node:path';
import type { ReactNode } from 'react';
import { act, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { initTestI18nFrom } from '../../../../../../test/i18nTestInstance';
import { createEffectiveAccess } from '../../../../../../test/effectiveAccess';
import { useUserStore } from '../../../../../shared/stores/userStore';

vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));

const client = vi.hoisted(() => ({
  getRegisterReviewers: vi.fn(),
  setRegisterReviewers: vi.fn(),
  getRegisterFlagLimits: vi.fn(),
  setRegisterFlagLimits: vi.fn(),
}));

vi.mock('../../../../../shared/lib/clients', () => ({ businessClient: client }));

import HistoryFlags from './HistoryFlags';

const locales = path.resolve(import.meta.dirname, '../../../../../locales');

const PEOPLE = [
  { userId: '31', name: 'Maya' },
  { userId: '32', name: 'Rana' },
];
const DEFAULTS = {
  voidsPerShift: 3,
  shortClose: '5.00',
  currency: 'USD',
  editsAfterClose: true,
};

function renderPage(): void {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false, staleTime: 300_000 } },
  });
  const wrapper = ({ children }: { children: ReactNode }): ReactNode => (
    <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>
  );
  render(<HistoryFlags />, { wrapper });
}

function signIn(options: Parameters<typeof createEffectiveAccess>[1]): void {
  useUserStore.setState({ user: { effectiveAccess: createEffectiveAccess(undefined, options) } });
}

const limits = () => within(screen.getByRole('group', { name: 'Limits' }));
const reviewers = () => within(screen.getByRole('group', { name: 'Reviewers' }));

beforeEach(async () => {
  vi.clearAllMocks();
  await initTestI18nFrom(locales, 'en');
  client.getRegisterReviewers.mockResolvedValue({ reviewerIds: [], options: PEOPLE });
  client.setRegisterReviewers.mockImplementation(async ({ reviewerIds }) => ({
    reviewerIds,
    options: PEOPLE,
  }));
  client.getRegisterFlagLimits.mockResolvedValue(DEFAULTS);
  client.setRegisterFlagLimits.mockImplementation(async (limits) => limits);
});

describe('History flags settings', () => {
  it.each([
    { isOwner: true },
    { isAdmin: true },
    { dashPermissions: ['hub:business:settings:manage' as const] },
  ])('saves the limits, an empty one as never, for %o', async (role) => {
    signIn(role);
    const ui = userEvent.setup();
    renderPage();

    const voids = await screen.findByLabelText('Orders one person voids in a shift');
    expect(voids).toHaveValue('3');
    expect(limits().getByRole('button', { name: 'Save' })).toBeDisabled();
    await ui.clear(voids);
    const short = screen.getByLabelText('Short at close (USD)');
    await ui.clear(short);
    await ui.type(short, '7.5');
    await ui.click(screen.getByRole('switch', { name: 'Changes after close' }));
    await ui.click(limits().getByRole('button', { name: 'Save' }));

    expect(client.setRegisterFlagLimits).toHaveBeenCalledWith({
      voidsPerShift: undefined,
      shortClose: '7.5',
      currency: 'USD',
      editsAfterClose: false,
    });
    expect(await limits().findByRole('status')).toHaveTextContent('Saved');
    expect(voids).toHaveValue('');
    expect(client.setRegisterReviewers).not.toHaveBeenCalled();
  });

  it('refuses a limit it cannot use and says which one', async () => {
    signIn({ isOwner: true });
    const ui = userEvent.setup();
    renderPage();

    const voids = await screen.findByLabelText('Orders one person voids in a shift');
    const short = screen.getByLabelText('Short at close (USD)');
    await ui.clear(voids);
    await ui.type(voids, '1001');
    await ui.clear(short);
    await ui.type(short, '5.005');
    await ui.click(limits().getByRole('button', { name: 'Save' }));
    expect(limits().getAllByRole('alert')).toHaveLength(2);
    expect(voids).toBeInvalid();
    expect(short).toBeInvalid();
    expect(client.setRegisterFlagLimits).not.toHaveBeenCalled();

    await ui.click(limits().getByRole('button', { name: 'Discard changes' }));
    expect(voids).toHaveValue('3');
    expect(short).toHaveValue('5.00');
    expect(limits().queryByRole('alert')).toBeNull();
  });

  it('chooses reviewers and goes back to the default when nobody is chosen', async () => {
    signIn({ isOwner: true });
    client.getRegisterReviewers.mockResolvedValue({ reviewerIds: ['31'], options: PEOPLE });
    const ui = userEvent.setup();
    renderPage();

    const maya = await screen.findByRole('checkbox', { name: 'Maya' });
    expect(maya).toBeChecked();
    expect(screen.getByText('1 of 20 chosen')).toBeInTheDocument();
    await ui.click(maya);
    expect(screen.getByText(/Nobody is chosen/)).toBeInTheDocument();
    await ui.click(reviewers().getByRole('button', { name: 'Save' }));
    expect(client.setRegisterReviewers).toHaveBeenCalledWith({ reviewerIds: [] });
    expect(await reviewers().findByRole('status')).toHaveTextContent('Saved');
  });

  it('searches a long list and stops at twenty people', async () => {
    signIn({ isOwner: true });
    const many = Array.from({ length: 21 }, (_, i) => ({ userId: `${i + 1}`, name: `P${i + 1}.` }));
    client.getRegisterReviewers.mockResolvedValue({
      reviewerIds: many.slice(0, 20).map((person) => person.userId),
      options: many,
    });
    const ui = userEvent.setup();
    renderPage();

    expect(await screen.findByRole('checkbox', { name: 'P21.' })).toBeDisabled();
    await ui.type(screen.getByRole('searchbox', { name: 'Search people' }), 'p7');
    expect(screen.getAllByRole('checkbox')).toHaveLength(1);
    await ui.click(screen.getByRole('checkbox', { name: 'P7.' }));
    await ui.clear(screen.getByRole('searchbox'));
    expect(screen.getByRole('checkbox', { name: 'P21.' })).toBeEnabled();
  });

  it('keeps the change when a save fails', async () => {
    signIn({ isOwner: true });
    client.setRegisterReviewers.mockRejectedValueOnce(new Error('offline'));
    const ui = userEvent.setup();
    renderPage();

    await ui.click(await screen.findByRole('checkbox', { name: 'Rana' }));
    await ui.click(reviewers().getByRole('button', { name: 'Save' }));
    expect(await reviewers().findByRole('alert')).toHaveTextContent('This could not be saved.');
    expect(screen.getByRole('checkbox', { name: 'Rana' })).toBeChecked();
    expect(reviewers().getByRole('button', { name: 'Save' })).toBeEnabled();
  });

  it('offers to try again when a setting cannot be read, and never reads it as empty', async () => {
    signIn({ isOwner: true });
    client.getRegisterFlagLimits.mockResolvedValueOnce({ currency: 'USD' });
    client.getRegisterReviewers.mockResolvedValueOnce({});
    const ui = userEvent.setup();
    renderPage();

    expect(await limits().findByRole('alert')).toBeInTheDocument();
    expect(await reviewers().findByRole('alert')).toBeInTheDocument();
    await ui.click(limits().getByRole('button', { name: 'Try again' }));
    expect(await screen.findByLabelText('Short at close (USD)')).toHaveValue('5.00');
  });

  it('is read only with view access and closed without it', async () => {
    signIn({ dashPermissions: ['hub:business:settings:view'] });
    renderPage();
    expect(await screen.findByLabelText('Short at close (USD)')).toBeDisabled();
    expect(await screen.findByRole('checkbox', { name: 'Maya' })).toBeDisabled();
    expect(screen.queryByRole('button', { name: 'Save' })).toBeNull();

    client.getRegisterFlagLimits.mockClear();
    act(() => signIn({}));
    expect(await screen.findByText(/You need access to business settings/)).toBeInTheDocument();
    expect(client.getRegisterFlagLimits).not.toHaveBeenCalled();
  });

  it('never shows one business the settings of another', async () => {
    signIn({ isOwner: true });
    renderPage();
    expect(await screen.findByRole('checkbox', { name: 'Maya' })).toBeInTheDocument();

    client.getRegisterReviewers.mockResolvedValue({
      reviewerIds: [],
      options: [{ userId: '41', name: 'Karim' }],
    });
    client.getRegisterFlagLimits.mockResolvedValue({ currency: 'LBP', editsAfterClose: true });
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
    expect(await screen.findByRole('checkbox', { name: 'Karim' })).toBeInTheDocument();
    expect(screen.queryByRole('checkbox', { name: 'Maya' })).toBeNull();
    expect(await screen.findByLabelText('Short at close (LBP)')).toHaveValue('');
  });

  it.each([
    ['fr', 'Modifications après la clôture', 'Enregistrer'],
    ['ar', 'التعديلات بعد الإغلاق', 'حفظ'],
  ])('reads and saves in %s', async (language, edits, save) => {
    await initTestI18nFrom(locales, language);
    signIn({ isAdmin: true });
    const ui = userEvent.setup();
    renderPage();
    await ui.click(await screen.findByRole('switch', { name: edits }));
    await ui.click(screen.getAllByRole('button', { name: save })[0]);
    expect(client.setRegisterFlagLimits).toHaveBeenCalledWith({
      ...DEFAULTS,
      editsAfterClose: false,
    });
  });
});
