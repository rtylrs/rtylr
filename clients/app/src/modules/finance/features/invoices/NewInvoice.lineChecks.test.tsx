import React from 'react';
import { fireEvent, render, screen, within } from '@testing-library/react';
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import NewInvoice from './NewInvoice';
import { initTestI18n } from '../../shared/testing/i18n';

const mocks = vi.hoisted(() => ({
  create: vi.fn(),
  updateStatus: vi.fn(),
  routeSearch: { clone: undefined as string | undefined, client: '42' as string | undefined },
  source: undefined as unknown,
}));

vi.mock('../../shared/lib/clients', () => ({
  listCrmCustomers: () =>
    Promise.resolve({ customers: [{ id: 42, name: 'Acme Corp', email: 'billing@acme.test' }] }),
}));
vi.mock('@tanstack/react-router', () => ({
  getRouteApi: () => ({ useSearch: () => mocks.routeSearch }),
  useNavigate: () => vi.fn(),
}));
vi.mock('@voxire/api', () => ({
  unwrap: (value: unknown) => Promise.resolve(value),
  getOneKitErrorMessage: (_error: unknown, fallback: string) => fallback,
}));
vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));
vi.mock('sonner', () => ({ toast: { error: vi.fn(), success: vi.fn() } }));
vi.mock('./useInvoices', () => ({
  useCreateInvoice: () => ({ mutate: mocks.create, isPending: false }),
  useUpdateInvoiceStatus: () => ({ mutate: mocks.updateStatus, isPending: false }),
  useInvoiceDetail: () => ({ data: mocks.source }),
}));
vi.mock('../../shared/hooks/queries/useSignedContracts', () => ({
  useSignedContracts: () => ({ data: null }),
}));
vi.mock('../../shared/hooks/queries/useWorkProjects', () => ({
  useWorkProjects: () => ({ data: null }),
}));
vi.mock('../../shared/components/PageHeader', () => ({ default: () => null }));

beforeAll(async () => {
  await initTestI18n('en');
});

beforeEach(() => {
  mocks.create.mockReset();
  mocks.updateStatus.mockReset();
  mocks.routeSearch = { clone: undefined, client: '42' };
  mocks.source = undefined;
});

const press = (name: RegExp) => fireEvent.click(screen.getByRole('button', { name }));
const line = (number: number) => {
  const row = within(screen.getAllByRole('row')[number]);
  return { description: row.getByLabelText('Description'), price: row.getByLabelText('Price') };
};
const type = (input: HTMLElement, value: string) => fireEvent.change(input, { target: { value } });

const openItems = async () => {
  render(<NewInvoice />);
  await screen.findByText('Acme Corp');
  press(/Items/);
};
const SAVES = [
  ['Save as Draft', /Save as Draft/],
  ['Save & Send', /Save & Send/],
] as const;

describe.each(SAVES)('%s from the last step, reached with the step strip', (_name, save) => {
  it.each([
    ['no description', '', '25.50', ['description']],
    ['a description of spaces', '   ', '25.50', ['description']],
    ['no price', 'Catering', '', ['price']],
    ['a price of 0', 'Catering', '0.00', ['price']],
    ['neither', '', '', ['description', 'price']],
  ] as const)('is refused for a line with %s', async (_case, description, price, marked) => {
    await openItems();
    type(line(1).description, description);
    type(line(1).price, price);
    press(/Preview/);
    press(save);

    expect(mocks.create).not.toHaveBeenCalled();
    expect(mocks.updateStatus).not.toHaveBeenCalled();
    expect(screen.getByRole('alert')).toHaveTextContent('Complete the marked lines');
    const texts = { description: 'Add a description', price: 'Enter a price above 0' };
    for (const field of ['description', 'price'] as const) {
      if ((marked as readonly string[]).includes(field)) {
        expect(line(1)[field]).toBeInvalid();
        expect(line(1)[field]).toHaveAccessibleDescription(expect.stringContaining(texts[field]));
      } else {
        expect(line(1)[field]).toBeValid();
        expect(line(1)[field]).not.toHaveAccessibleDescription();
      }
    }
    expect(line(1)[marked[0]]).toHaveFocus();
  });

  it('points at the second line, and saves both once it is corrected', async () => {
    await openItems();
    type(line(1).description, 'Catering');
    type(line(1).price, '25.50');
    press(/Add line item/);
    press(/Preview/);
    press(save);

    expect(line(1).description).toBeValid();
    expect(line(2).description).toHaveFocus();
    press(/Add line item/);
    expect(line(3).description).toBeValid();
    press(/Remove line 3/);

    type(line(2).description, 'Delivery');
    expect(line(2).description).toBeValid();
    expect(line(2).price).toBeInvalid();
    type(line(2).price, '10');
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
    press(/Preview/);
    press(save);
    expect(mocks.create).toHaveBeenCalledTimes(1);
    expect(mocks.create.mock.calls[0][0].items).toMatchObject([
      { description: 'Catering', unitPrice: 25.5 },
      { description: 'Delivery', unitPrice: 10 },
    ]);
  });
});

it('goes back to the line again when the same save is refused twice', async () => {
  await openItems();
  for (const _attempt of [1, 2]) {
    press(/Preview/);
    press(/Save as Draft/);
    expect(line(1).description).toHaveFocus();
  }
});

it('marks nothing before a save was refused', async () => {
  await openItems();
  expect(line(1).description).toBeValid();
  expect(line(1).price).toBeValid();
  expect(screen.queryByRole('alert')).not.toBeInTheDocument();
});

it('opens a clone of an old invoice with an unpriced line, and lets it be corrected', async () => {
  mocks.routeSearch = { clone: '9', client: undefined };
  mocks.source = {
    id: '9',
    client: 'Old Client',
    amount: 0,
    currency: 'USD',
    paid: 0,
    status: 'Draft',
    issuedDate: '2026-08-01',
    dueDate: '2026-08-31',
    items: [{ id: 's', description: '2026-08-01 Design', quantity: 2, unitPrice: 0, taxRate: 0 }],
  };
  render(<NewInvoice />);
  await screen.findByText('Old Client');
  press(/Preview/);
  press(/Save as Draft/);
  expect(mocks.create).not.toHaveBeenCalled();
  expect(line(1).description).toHaveValue('2026-08-01 Design');
  expect(line(1).price).toHaveFocus();
  type(line(1).price, '40');
  press(/Preview/);
  press(/Save as Draft/);
  expect(mocks.create.mock.calls[0][0].items).toMatchObject([{ quantity: 2, unitPrice: 40 }]);
});

describe('a clone of an old invoice with a line of no quantity', () => {
  const openClone = async (quantity: number) => {
    mocks.routeSearch = { clone: '9', client: undefined };
    mocks.source = {
      id: '9',
      client: 'Old Client',
      amount: 0,
      currency: 'USD',
      paid: 0,
      status: 'Draft',
      issuedDate: '2026-08-01',
      dueDate: '2026-08-31',
      items: [{ id: 's', description: 'Design', quantity, unitPrice: 40, taxRate: 0 }],
    };
    render(<NewInvoice />);
    await screen.findByText('Old Client');
  };
  const quantityOf = (number: number) =>
    within(screen.getAllByRole('row')[number]).getByLabelText('Qty');

  it.each([0, 0.0004])('is not saved with a quantity of %s until it is corrected', async (old) => {
    await openClone(old);
    press(/Preview/);
    press(/Save as Draft/);
    expect(mocks.create).not.toHaveBeenCalled();
    expect(quantityOf(1)).toBeInvalid();
    expect(quantityOf(1)).toHaveAccessibleDescription('Enter a quantity above 0');
    expect(quantityOf(1)).toHaveFocus();
    expect(line(1).price).toBeValid();

    type(quantityOf(1), '2');
    expect(quantityOf(1)).toBeValid();
    press(/Preview/);
    press(/Save as Draft/);
    expect(mocks.create.mock.calls[0][0].items).toMatchObject([{ quantity: 2, unitPrice: 40 }]);
  });

  it.each([
    ['ar', /المعاينة/, /حفظ كمسودة/, 'أدخل كمية أكبر من 0'],
    ['fr', /Aperçu/, /Enregistrer comme brouillon/, 'Saisissez une quantité supérieure à 0'],
  ])('says so in %s', async (language, preview, save, message) => {
    await initTestI18n(language);
    await openClone(0);
    press(preview);
    press(save);
    expect(screen.getByText(message)).toBeInTheDocument();
    await initTestI18n('en');
  });
});

describe('the words at the line', () => {
  afterEach(async () => {
    await initTestI18n('en');
  });

  it.each([
    [
      'ar',
      /المعاينة/,
      /حفظ كمسودة/,
      'أضف وصفًا',
      'أدخل سعرًا أكبر من 0',
      'أكمل البنود المشار إليها',
    ],
    [
      'fr',
      /Aperçu/,
      /Enregistrer comme brouillon/,
      'Ajoutez une description',
      'Saisissez un prix supérieur à 0',
      'Complétez les lignes signalées',
    ],
  ])('are in %s', async (language, preview, save, description, price, summary) => {
    await initTestI18n(language);
    render(<NewInvoice />);
    await screen.findByText('Acme Corp');
    press(preview);
    press(save);
    expect(screen.getByRole('alert')).toHaveTextContent(summary);
    expect(screen.getByText(description)).toBeInTheDocument();
    expect(screen.getByText(price)).toBeInTheDocument();
  });
});
