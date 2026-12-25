import React from 'react';
import { fireEvent, render, screen, within } from '@testing-library/react';
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import NewExpense from './NewExpense';
import { FinanceSettingsReadyContext } from '../../shared/lib/financeSettingsReady';
import { initTestI18n } from '../../shared/testing/i18n';

const mocks = vi.hoisted(() => ({
  mutate: vi.fn(),
  navigate: vi.fn(),
  useErpSuppliers: vi.fn(),
}));

vi.mock('@voxire/components', () => ({ HelmetContainer: () => null }));
vi.mock('motion/react', () => ({
  motion: { div: ({ children }: { children?: React.ReactNode }) => <div>{children}</div> },
}));
vi.mock('@tanstack/react-router', () => ({
  useNavigate: () => mocks.navigate,
  Link: ({ children }: { children?: React.ReactNode }) => <a href="#">{children}</a>,
}));
vi.mock('sonner', () => ({ toast: { error: vi.fn(), success: vi.fn() } }));
vi.mock('../../shared/components/ReceiptUpload', () => ({ default: () => null }));
vi.mock('../../shared/lib/settings', () => ({
  useSettings: (select: (s: { currency: string }) => unknown) => select({ currency: 'USD' }),
}));
vi.mock('../../shared/hooks/useExpenseCategories', () => ({
  useExpenseCategories: () => ({ data: [{ id: 11, name: 'Supplies', color: '' }] }),
}));
vi.mock('./useExpenses', () => ({
  useCreateExpense: () => ({ mutate: mocks.mutate, isPending: false }),
}));
vi.mock('../../shared/hooks/queries/useErpSuppliers', () => ({
  useErpSuppliers: mocks.useErpSuppliers,
}));

beforeAll(async () => {
  await initTestI18n('en');
});

beforeEach(() => {
  vi.clearAllMocks();
  window.localStorage.clear();
});

function fillIn(): void {
  fireEvent.change(screen.getByPlaceholderText('Client dinner, Uber ride...'), {
    target: { value: 'Eggs' },
  });
  const amount = document.querySelector<HTMLInputElement>('input[inputmode="decimal"]')!;
  fireEvent.change(amount, { target: { value: '12.50' } });
  fireEvent.change(screen.getByRole('combobox', { name: 'Category' }), {
    target: { value: '11' },
  });
}

describe('NewExpense', () => {
  it('records the supplier picked, and keeps its name as who was paid', () => {
    mocks.useErpSuppliers.mockReturnValue({
      data: [
        { id: '501', name: 'Fresh Farms' },
        { id: '503', name: 'Paper Ltd' },
      ],
      isLoading: false,
    });
    render(<NewExpense />);
    expect(screen.getByRole('textbox', { name: 'Vendor' })).toBeInTheDocument();

    fireEvent.change(screen.getByRole('combobox', { name: 'Supplier' }), {
      target: { value: '501' },
    });
    // The supplier names who was paid, so the free text field goes away.
    expect(screen.queryByRole('textbox', { name: 'Vendor' })).not.toBeInTheDocument();
    fillIn();
    fireEvent.click(screen.getByRole('button', { name: /Submit/ }));

    expect(mocks.mutate).toHaveBeenCalledWith(
      expect.objectContaining({ supplierId: '501', vendor: 'Fresh Farms', description: 'Eggs' }),
      expect.anything()
    );
  });

  it('sends no supplier when none is picked', () => {
    mocks.useErpSuppliers.mockReturnValue({
      data: [{ id: '501', name: 'Fresh Farms' }],
      isLoading: false,
    });
    render(<NewExpense />);
    fireEvent.change(screen.getByRole('textbox', { name: 'Vendor' }), {
      target: { value: 'Corner shop' },
    });
    fillIn();
    fireEvent.click(screen.getByRole('button', { name: /Submit/ }));

    const [sent] = mocks.mutate.mock.calls[0];
    expect(sent.supplierId).toBeUndefined();
    expect(sent.vendor).toBe('Corner shop');
  });

  it('explains why there is no picker when suppliers cannot be read', () => {
    mocks.useErpSuppliers.mockReturnValue({ data: null, isLoading: false });
    render(<NewExpense />);

    expect(screen.queryByRole('combobox', { name: 'Supplier' })).not.toBeInTheDocument();
    expect(
      screen.getByText('Suppliers could not be loaded. Name who was paid below.')
    ).toBeInTheDocument();
    expect(screen.getByRole('textbox', { name: 'Vendor' })).toBeInTheDocument();
  });

  it('offers Whish and OMT as ways to pay', () => {
    mocks.useErpSuppliers.mockReturnValue({ data: [], isLoading: false });
    render(<NewExpense />);

    const methods = within(screen.getByRole('combobox', { name: 'Paid with' }))
      .getAllByRole('option')
      .map((o) => o.textContent);
    expect(methods).toEqual(['Card', 'Cash', 'Bank transfer', 'Whish', 'OMT', 'Other']);
  });
});

describe('NewExpense without the business settings', () => {
  it('keeps Submit off so nothing is saved in a default currency', () => {
    mocks.useErpSuppliers.mockReturnValue({ data: [], isLoading: false });
    render(
      <FinanceSettingsReadyContext.Provider value={false}>
        <NewExpense />
      </FinanceSettingsReadyContext.Provider>
    );
    fireEvent.change(screen.getByRole('textbox', { name: 'Vendor' }), {
      target: { value: 'Corner shop' },
    });
    fillIn();
    const submit = screen.getByRole('button', { name: /Submit/ });
    expect(submit).toBeDisabled();
    fireEvent.click(submit);

    expect(mocks.mutate).not.toHaveBeenCalled();
  });
});
