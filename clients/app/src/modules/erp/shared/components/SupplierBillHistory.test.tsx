import React from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import SupplierBillHistory from './SupplierBillHistory';
import { initTestI18n } from '../testing/i18n';

const mocks = vi.hoisted(() => ({
  useSupplierBills: vi.fn(),
  useSupplierExpenses: vi.fn(),
}));

vi.mock('../hooks/queries/useSupplierBills', () => ({
  SUPPLIER_BILLS_PAGE_SIZE: 50,
  useSupplierBills: mocks.useSupplierBills,
}));
vi.mock('../hooks/queries/useSupplierExpenses', () => ({
  SUPPLIER_EXPENSES_PAGE_SIZE: 50,
  useSupplierExpenses: mocks.useSupplierExpenses,
}));
vi.mock('../hooks/useErpCurrency', () => ({ useErpCurrency: () => 'USD' }));

beforeAll(async () => {
  await initTestI18n('en');
});

beforeEach(() => {
  vi.clearAllMocks();
});

const done = (data: unknown) => ({ data, isPending: false });

const milk = {
  id: 'e1',
  description: 'Milk delivery',
  status: 'approved',
  amount: 42.5,
  currency: 'USD',
  expenseDate: '2026-12-02',
};

describe('SupplierBillHistory', () => {
  it('reads nothing until History is opened', () => {
    mocks.useSupplierBills.mockReturnValue(done(undefined));
    mocks.useSupplierExpenses.mockReturnValue(done(undefined));

    render(<SupplierBillHistory supplier={{ id: '501' }} />);
    expect(mocks.useSupplierBills).toHaveBeenLastCalledWith('501', false);
    expect(mocks.useSupplierExpenses).toHaveBeenLastCalledWith('501', false);
    expect(screen.getByRole('button', { name: 'History' })).toHaveAttribute(
      'aria-expanded',
      'false'
    );

    fireEvent.click(screen.getByRole('button', { name: 'History' }));
    expect(mocks.useSupplierBills).toHaveBeenLastCalledWith('501', true);
    expect(mocks.useSupplierExpenses).toHaveBeenLastCalledWith('501', true);
  });

  it('lists the bills and the expenses paid to the supplier, newest first', () => {
    mocks.useSupplierBills.mockReturnValue(
      done([{ id: 'b1', status: 'overdue', amount: 300, dueDate: '2026-11-15', currency: 'USD' }])
    );
    mocks.useSupplierExpenses.mockReturnValue(done([milk]));

    render(<SupplierBillHistory supplier={{ id: '501' }} />);
    fireEvent.click(screen.getByRole('button', { name: 'History' }));

    expect(screen.getByRole('button', { name: /History \(2\)/ })).toBeInTheDocument();
    const rows = screen.getAllByRole('listitem');
    expect(rows[0]).toHaveTextContent('Milk delivery');
    expect(rows[0]).toHaveTextContent('Approved');
    expect(rows[0]).toHaveTextContent('$42.50');
    expect(rows[1]).toHaveTextContent('Bill');
    expect(rows[1]).toHaveTextContent('Overdue');
    expect(rows[1]).toHaveTextContent('$300.00');
  });

  it('says it is loading while the reads run', () => {
    mocks.useSupplierBills.mockReturnValue({ data: undefined, isPending: true });
    mocks.useSupplierExpenses.mockReturnValue(done([milk]));

    render(<SupplierBillHistory supplier={{ id: '501' }} />);
    fireEvent.click(screen.getByRole('button', { name: 'History' }));
    expect(screen.getByText('Loading history…')).toBeInTheDocument();
    expect(screen.queryByText('Milk delivery')).not.toBeInTheDocument();
  });

  it('shows the expenses alone when Finance bills cannot be read', () => {
    mocks.useSupplierBills.mockReturnValue(done(null));
    mocks.useSupplierExpenses.mockReturnValue(done([{ ...milk, description: 'Ice' }]));

    render(<SupplierBillHistory supplier={{ id: '501' }} />);
    fireEvent.click(screen.getByRole('button', { name: 'History' }));
    expect(screen.getByRole('button', { name: /History \(1\)/ })).toBeInTheDocument();
    expect(screen.getByText('Ice')).toBeInTheDocument();
  });

  it('says the history could not be read rather than showing it empty when Finance is out of reach', () => {
    mocks.useSupplierBills.mockReturnValue(done(null));
    mocks.useSupplierExpenses.mockReturnValue(done(null));

    render(<SupplierBillHistory supplier={{ id: '501' }} />);
    fireEvent.click(screen.getByRole('button', { name: 'History' }));
    expect(screen.getByText('Bills and expenses could not be read')).toBeInTheDocument();
    expect(screen.queryByText('No bills or expenses yet')).not.toBeInTheDocument();
  });

  it('says when a supplier has no bills or expenses', () => {
    mocks.useSupplierBills.mockReturnValue(done([]));
    mocks.useSupplierExpenses.mockReturnValue(done([]));

    render(<SupplierBillHistory supplier={{ id: '501' }} />);
    fireEvent.click(screen.getByRole('button', { name: 'History' }));
    expect(screen.getByText('No bills or expenses yet')).toBeInTheDocument();
  });

  it('labels a full page as the latest rows, not the total', () => {
    mocks.useSupplierBills.mockReturnValue(done([]));
    mocks.useSupplierExpenses.mockReturnValue(
      done(Array.from({ length: 50 }, (_, i) => ({ ...milk, id: `e${i}` })))
    );

    render(<SupplierBillHistory supplier={{ id: '501' }} />);
    fireEvent.click(screen.getByRole('button', { name: 'History' }));
    expect(screen.getByRole('button', { name: 'History (latest 50)' })).toBeInTheDocument();
    expect(
      screen.getByText('Showing the latest 50 bills and the latest 50 expenses')
    ).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /History \(50\)/ })).not.toBeInTheDocument();
  });
});
