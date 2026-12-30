import React from 'react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { toast } from 'sonner';
import { initTestI18n } from '../../shared/testing/i18n';
import Invoices from './Invoices';

const client = vi.hoisted(() => ({
  listInvoices: vi.fn(),
  getInvoice: vi.fn(),
  sendInvoice: vi.fn(),
}));

vi.mock('@voxire/api', async (original) => ({
  ...(await original<typeof import('@voxire/api')>()),
  createOneKitClient: () => client,
  getOneKitErrorMessage: (_error: unknown, fallback: string) => fallback,
}));
vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));
vi.mock('@tanstack/react-router', () => ({
  Link: ({ children }: { children?: React.ReactNode }) => <span>{children}</span>,
  useNavigate: () => vi.fn(),
}));
vi.mock('sonner', () => ({ toast: { error: vi.fn(), success: vi.fn() } }));
vi.mock('../../shared/hooks/queries/useUnbilledBillableEntries', () => ({
  useUnbilledBillableEntries: () => ({ data: [], isFetched: true }),
}));
vi.mock('../../shared/components/PageHeader', () => ({
  default: ({ actions }: { actions?: React.ReactNode }) => <div>{actions}</div>,
}));

const line = (description: string, unitPrice?: number) => ({
  description,
  unitPrice,
  quantity: 1,
  taxRate: 0,
});
const invoice = (id: string, status: string, items: unknown[]) => ({
  id,
  invoiceNumber: `INV-${id}`,
  clientName: `Client ${id}`,
  clientEmail: `client${id}@example.test`,
  status,
  issueDate: '2026-08-01',
  dueDate: '2026-08-31',
  currency: 'USD',
  total: 10,
  amountPaid: 0,
  items,
});

const COMPLETE = [line('Design', 40)];
const DATA = {
  '1': invoice('1', 'draft', COMPLETE),
  '2': invoice('2', 'draft', [line('Design', 40), line('  ', 5)]),
  '3': invoice('3', 'draft', [line('Hours')]),
  '4': invoice('4', 'sent', [line('', 0)]),
  '5': invoice('5', 'draft', COMPLETE),
  '6': { ...invoice('6', 'draft', COMPLETE), clientEmail: '' },
  '7': { ...invoice('7', 'draft', [line('Hours')]), clientEmail: '  ' },
  '8': { ...invoice('8', 'overdue', COMPLETE), clientEmail: undefined },
  '9': invoice('9', 'cancelled', COMPLETE),
  '10': invoice('10', 'void', COMPLETE),
  '11': invoice('11', 'paid', COMPLETE),
};
type Id = keyof typeof DATA;

const open = async (...ids: Id[]) => {
  client.listInvoices.mockResolvedValue({
    invoices: ids.map((id) => ({ ...DATA[id], items: undefined })),
    hasMore: false,
  });
  render(
    <QueryClientProvider client={new QueryClient()}>
      <Invoices />
    </QueryClientProvider>
  );
  await screen.findByText(`INV-${ids[0]}`);
};
const select = (...rows: number[]) =>
  rows.forEach((row) => fireEvent.click(screen.getAllByRole('checkbox')[row - 1]));
const press = (name: string | RegExp) => fireEvent.click(screen.getByRole('button', { name }));
const pressIn = (name: string | RegExp) =>
  fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name }));
const reads = () => client.getInvoice.mock.calls.map(([request]) => request.id);
const sends = () => client.sendInvoice.mock.calls.map(([request]) => request.id);

beforeEach(async () => {
  vi.clearAllMocks();
  await initTestI18n('en');
  client.getInvoice.mockImplementation(({ id }: { id: Id }) =>
    Promise.resolve({ invoice: DATA[id], payments: [] })
  );
  client.sendInvoice.mockResolvedValue({ message: 'sent' });
});

describe('sending the selected invoices', () => {
  it('asks nothing more when every draft is complete', async () => {
    await open('1', '5');
    select(1, 2);
    press('Send 2');
    expect(await screen.findByRole('dialog', { name: 'Send 1' })).toBeInTheDocument();
    pressIn('Send Invoice');
    expect(await screen.findByRole('dialog', { name: 'Send 5' })).toBeInTheDocument();
    pressIn('Send Invoice');
    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument());
    expect(sends()).toEqual(['1', '5']);
    expect(reads()).toEqual(['1', '5']);
  });

  it('leaves out cancelled and paid invoices', async () => {
    await open('1', '9', '10', '11', '8');
    const boxes = screen.getAllByRole<HTMLInputElement>('checkbox');
    expect(boxes.map((box) => box.disabled)).toEqual([false, true, true, true, false]);
  });

  it('does not question the lines of an invoice that was already sent', async () => {
    await open('4');
    select(1);
    press('Send 1');
    expect(await screen.findByRole('dialog', { name: 'Send 4' })).toBeInTheDocument();
    expect(reads()).toEqual(['4']);
  });

  const ask = async () => {
    await open('1', '2', '3', '4');
    select(1, 2, 3, 4);
    press('Send 4');
    const dialog = await screen.findByRole('dialog', { name: 'Send anyway?' });
    expect(reads()).toEqual(['1', '2', '3', '4']);
    return dialog;
  };

  it('names the incomplete invoices, with the focus on the safe button', async () => {
    const dialog = await ask();
    const named = within(dialog).getAllByRole('listitem');
    expect(named.map((item) => item.textContent)).toEqual(['INV-2 Client 2', 'INV-3 Client 3']);
    await waitFor(() =>
      expect(within(dialog).getByRole('button', { name: 'Cancel' })).toHaveFocus()
    );
    expect(sends()).toEqual([]);
  });

  it('sends none when it is cancelled, and keeps the selection', async () => {
    await ask();
    pressIn('Cancel');
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Send 4' })).toBeInTheDocument();
    expect(sends()).toEqual([]);
  });

  it.each([
    ['Send only the complete ones (2)', ['1', '4']],
    ['Send all (4)', ['1', '2', '3', '4']],
  ])('%s: one request for each confirmation', async (choice, ids) => {
    await ask();
    pressIn(choice);
    for (const [index, id] of ids.entries()) {
      expect(await screen.findByRole('dialog', { name: `Send ${id}` })).toBeInTheDocument();
      expect(sends()).toEqual(ids.slice(0, index));
      pressIn('Send Invoice');
    }
    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument());
    expect(sends()).toEqual(ids);
  });

  it('offers no complete ones when there are none', async () => {
    await open('2', '3');
    select(1, 2);
    press('Send 2');
    const dialog = await screen.findByRole('dialog', { name: 'Send anyway?' });
    expect(within(dialog).queryByRole('button', { name: /complete/ })).not.toBeInTheDocument();
  });

  it('asks once for a single incomplete draft, and names its lines', async () => {
    await open('2');
    select(1);
    press('Send 1');
    const dialog = await screen.findByRole('dialog', { name: 'Send anyway?' });
    expect(within(dialog).getByText('Line 2: no description')).toBeInTheDocument();
    pressIn('Send anyway');
    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument());
    expect(sends()).toEqual(['2']);
  });

  it('sends nothing and says so when the lines cannot be read', async () => {
    client.getInvoice.mockRejectedValue(new Error('offline'));
    await open('1', '2');
    select(1, 2);
    press('Send 2');
    await waitFor(() =>
      expect(toast.error).toHaveBeenCalledWith(
        'The invoice lines could not be checked, so nothing was sent. Try again.'
      )
    );
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    expect(sends()).toEqual([]);
  });

  it('drops the check when the selection changed meanwhile', async () => {
    let answer = (_value: unknown): void => undefined;
    client.getInvoice.mockReturnValue(new Promise((resolve) => (answer = resolve)));
    await open('2', '3');
    select(1);
    press('Send 1');
    expect(await screen.findByRole('button', { name: 'Checking...' })).toBeInTheDocument();
    select(2);
    await act(async () => answer({ invoice: DATA['2'], payments: [] }));
    expect(await screen.findByRole('button', { name: 'Send 2' })).toBeInTheDocument();
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });

  it('also checks a draft selected on another page', async () => {
    client.listInvoices.mockImplementation(({ page }: { page: number }) =>
      Promise.resolve({
        invoices: [{ ...DATA[page === 1 ? '2' : '1'], items: undefined }],
        hasMore: page === 1,
      })
    );
    render(
      <QueryClientProvider client={new QueryClient()}>
        <Invoices />
      </QueryClientProvider>
    );
    await screen.findByText('INV-2');
    select(1);
    press('Next');
    await screen.findByText('INV-1');
    press('Send 1');
    expect(await screen.findByRole('dialog', { name: 'Send anyway?' })).toBeInTheDocument();
    expect(reads()).toEqual(['2']);
  });
});

describe('sending selected invoices without an email address', () => {
  const NONE = 'These invoices have no email address, so nothing will be emailed for them:';
  const LINES = 'These invoices have lines without a description or a price:';
  const ask = async (...ids: Id[]) => {
    await open(...ids);
    select(...ids.map((_id, index) => index + 1));
    press(`Send ${ids.length}`);
    return within(await screen.findByRole('dialog', { name: 'Send anyway?' }));
  };

  it('names them, with the focus on the safe button', async () => {
    const dialog = await ask('1', '6', '8');
    const list = within(dialog.getByRole('list', { name: NONE })).getAllByRole('listitem');
    expect(list.map((item) => item.textContent)).toEqual(['INV-6 Client 6', 'INV-8 Client 8']);
    expect(dialog.queryByText(LINES)).not.toBeInTheDocument();
    await waitFor(() => expect(dialog.getByRole('button', { name: 'Cancel' })).toHaveFocus());
    expect(sends()).toEqual([]);
  });

  it('leaves them out when the person asks for that', async () => {
    await ask('1', '6', '8');
    pressIn('Send only the ones with an email (1)');
    pressIn('Send Invoice');
    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument());
    expect(sends()).toEqual(['1']);
    expect(toast.success).toHaveBeenCalledWith('Invoice sent to client1@example.test');
  });

  it('marks them as sent, one request for each confirmation, and says that', async () => {
    await ask('1', '6');
    pressIn('Go on with all (2)');
    pressIn('Send Invoice');
    expect(await screen.findByRole('dialog', { name: 'No email address' })).toBeInTheDocument();
    expect(sends()).toEqual(['1']);
    pressIn('Mark as sent');
    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument());
    expect(sends()).toEqual(['1', '6']);
    expect(vi.mocked(toast.success).mock.calls).toEqual([
      ['Invoice sent to client1@example.test'],
      ['Invoice marked as sent. Nothing was emailed.'],
    ]);
  });

  it('asks about the lines and the email in one question', async () => {
    const dialog = await ask('1', '2', '6', '7');
    const named = (name: string) =>
      within(dialog.getByRole('list', { name }))
        .getAllByRole('listitem')
        .map((item) => item.textContent);
    expect(named(NONE)).toEqual(['INV-6 Client 6', 'INV-7 Client 7']);
    expect(named(LINES)).toEqual(['INV-2 Client 2', 'INV-7 Client 7']);
    pressIn('Send only the complete ones with an email (1)');
    expect(await screen.findByRole('dialog', { name: 'Send 1' })).toBeInTheDocument();
  });

  it('can leave out only the ones without an email', async () => {
    const dialog = await ask('2', '6');
    expect(dialog.queryByRole('button', { name: /complete ones/ })).not.toBeInTheDocument();
    pressIn('Send only the ones with an email (1)');
    expect(await screen.findByRole('dialog', { name: 'Send 2' })).toBeInTheDocument();
    pressIn('Send Invoice');
    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument());
    expect(sends()).toEqual(['2']);
  });

  it('says both things at once for a single invoice', async () => {
    await open('7');
    select(1);
    press('Send 1');
    const dialog = within(await screen.findByRole('dialog', { name: 'Mark as sent anyway?' }));
    expect(dialog.getByText('Line 1: no price')).toBeInTheDocument();
    expect(dialog.getByText(/^This invoice has no email address/)).toBeInTheDocument();
    pressIn('Mark as sent');
    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument());
    expect(sends()).toEqual(['7']);
  });
});

describe('the Send button of a row', () => {
  it('asks first when there is no email address', async () => {
    await open('6');
    press('Send invoice 6');
    const dialog = within(await screen.findByRole('dialog', { name: 'No email address' }));
    await waitFor(() => expect(dialog.getByRole('button', { name: 'Cancel' })).toHaveFocus());
    pressIn('Cancel');
    expect(sends()).toEqual([]);
  });

  it('sends a complete draft as before', async () => {
    await open('1');
    press('Send invoice 1');
    expect(await screen.findByRole('dialog', { name: 'Send 1' })).toBeInTheDocument();
    pressIn('Send Invoice');
    await waitFor(() => expect(sends()).toEqual(['1']));
  });

  it('asks first for an incomplete draft', async () => {
    await open('3');
    press('Send invoice 3');
    const dialog = await screen.findByRole('dialog', { name: 'Send anyway?' });
    expect(within(dialog).getByText('Line 1: no price')).toBeInTheDocument();
    pressIn('Cancel');
    expect(sends()).toEqual([]);
  });
});
