import React from 'react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { toast } from 'sonner';
import { initTestI18n } from '../../shared/testing/i18n';
import { createEffectiveAccess } from '../../../../../test/effectiveAccess';
import InvoiceDetail from './InvoiceDetail';

const client = vi.hoisted(() => ({ getInvoice: vi.fn(), sendInvoice: vi.fn() }));

vi.mock('../../../../shared/stores/userStore', () => {
  const state = () => {
    const effectiveAccess = createEffectiveAccess('finance', { isOwner: true });
    return { user: { effectiveAccess }, effectiveAccess };
  };
  return {
    useUserStore: Object.assign(
      (selector: (value: ReturnType<typeof state>) => unknown) => selector(state()),
      { getState: state, subscribe: () => () => undefined }
    ),
  };
});
vi.mock('@voxire/api', async (original) => ({
  ...(await original<typeof import('@voxire/api')>()),
  createOneKitClient: () => client,
  getOneKitErrorMessage: (_error: unknown, fallback: string) => fallback,
}));
vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));
vi.mock('@tanstack/react-router', () => ({
  getRouteApi: () => ({ useParams: () => ({ id: '7' }) }),
  useNavigate: () => vi.fn(),
}));
vi.mock('sonner', () => ({ toast: { error: vi.fn(), success: vi.fn() } }));
vi.mock('../../shared/hooks/queries/useWorkProjects', () => ({
  useWorkProjects: () => ({ data: null }),
}));
vi.mock('../../shared/components/PageHeader', () => ({
  default: ({ actions }: { actions?: React.ReactNode }) => <div>{actions}</div>,
}));
vi.mock('../../shared/components/InvoicePreview', () => ({ default: () => null }));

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

const open = async (
  status: string,
  items: unknown[],
  button = 'Send',
  clientEmail: string | undefined = 'client7@example.test'
) => {
  client.getInvoice.mockResolvedValue({
    invoice: { ...invoice('7', status, items), clientEmail },
    payments: [],
  });
  render(
    <QueryClientProvider client={new QueryClient()}>
      <InvoiceDetail />
    </QueryClientProvider>
  );
  fireEvent.click(await screen.findByRole('button', { name: button }));
  return within(screen.getByRole('dialog'));
};
const INCOMPLETE = [line('Design', 40), line(' ', 5), line('Hours'), line('', 0)];

beforeEach(async () => {
  vi.clearAllMocks();
  await initTestI18n('en');
  client.sendInvoice.mockResolvedValue({ message: 'sent' });
});

describe('sending from the page of an invoice', () => {
  it('names the incomplete lines of a draft, with the focus on the safe button', async () => {
    const dialog = await open('draft', INCOMPLETE);
    expect(screen.getByRole('dialog')).toHaveAccessibleName('Send anyway?');
    expect(dialog.getAllByRole('listitem').map((item) => item.textContent)).toEqual([
      'Line 2: no description',
      'Line 3: no price Hours',
      'Line 4: no description and no price',
    ]);
    await waitFor(() => expect(dialog.getByRole('button', { name: 'Cancel' })).toHaveFocus());
    fireEvent.click(dialog.getByRole('button', { name: 'Cancel' }));
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    expect(client.sendInvoice).not.toHaveBeenCalled();
  });

  it('sends once when it is confirmed, however often it is pressed', async () => {
    const dialog = await open('draft', INCOMPLETE);
    const send = dialog.getByRole('button', { name: 'Send anyway' });
    fireEvent.click(send);
    fireEvent.click(send);
    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument());
    expect(client.sendInvoice).toHaveBeenCalledTimes(1);
    expect(client.sendInvoice.mock.calls[0][0]).toEqual({ id: '7' });
  });

  it.each([
    ['a complete draft', 'draft', [line('Design', 40)], 'Send'],
    ['an invoice sent before', 'sent', INCOMPLETE, 'Send again'],
  ])('sends %s as before', async (_case, status, items, button) => {
    const dialog = await open(status, items, button);
    expect(screen.getByRole('dialog')).toHaveAccessibleName('Send 7');
    expect(dialog.queryByRole('list')).not.toBeInTheDocument();
    fireEvent.click(dialog.getByRole('button', { name: 'Send Invoice' }));
    await waitFor(() => expect(client.sendInvoice).toHaveBeenCalledTimes(1));
    await waitFor(() =>
      expect(toast.success).toHaveBeenCalledWith('Invoice sent to client7@example.test')
    );
  });

  it.each([
    ['a draft', 'draft', 'Send', ''],
    ['a draft with an email of spaces', 'draft', 'Send', '   '],
    ['an overdue invoice', 'overdue', 'Send again', ''],
  ])('asks before %s without an email is marked as sent', async (_case, status, button, email) => {
    const dialog = await open(status, [line('Design', 40)], button, email);
    expect(screen.getByRole('dialog')).toHaveAccessibleName('No email address');
    expect(dialog.getByText(/nothing will be emailed/)).toBeInTheDocument();
    expect(dialog.queryByText(/will be sent to the recipient/)).not.toBeInTheDocument();
    await waitFor(() => expect(dialog.getByRole('button', { name: 'Cancel' })).toHaveFocus());
    const mark = dialog.getByRole('button', { name: 'Mark as sent' });
    fireEvent.click(mark);
    fireEvent.click(mark);
    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument());
    expect(client.sendInvoice).toHaveBeenCalledTimes(1);
    expect(vi.mocked(toast.success).mock.calls).toEqual([
      ['Invoice marked as sent. Nothing was emailed.'],
    ]);
  });

  it('asks about the lines and the email in one question', async () => {
    const dialog = await open('draft', INCOMPLETE, 'Send', '');
    expect(screen.getByRole('dialog')).toHaveAccessibleName('Mark as sent anyway?');
    expect(dialog.getAllByRole('listitem')).toHaveLength(3);
    expect(dialog.getByText(/nothing will be emailed/)).toBeInTheDocument();
    fireEvent.click(dialog.getByRole('button', { name: 'Cancel' }));
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    expect(client.sendInvoice).not.toHaveBeenCalled();
  });

  it.each([
    ['ar', 'إرسال', 'لا يوجد عنوان بريد إلكتروني', 'وضع علامة «مرسلة»'],
    ['fr', 'Envoyer', 'Aucune adresse e-mail', 'Marquer comme envoyée'],
  ])('asks about the email in %s', async (language, button, title, mark) => {
    await initTestI18n(language);
    const dialog = await open('draft', [line('Design', 40)], button, '');
    expect(dialog.getByRole('heading')).toHaveTextContent(title);
    expect(dialog.getByRole('button', { name: mark })).toBeInTheDocument();
  });

  it.each([
    ['ar', 'إرسال', 'هل تريد الإرسال رغم ذلك؟', 'البند 2: بلا وصف'],
    ['fr', 'Envoyer', 'Envoyer quand même\u00a0?', 'Ligne 2\u00a0: sans description'],
  ])('asks in %s', async (language, button, title, words) => {
    await initTestI18n(language);
    const dialog = await open('draft', INCOMPLETE, button);
    expect(dialog.getByRole('heading').textContent).toBe(title);
    expect(dialog.getAllByRole('listitem')[0].textContent).toBe(words);
  });
});
