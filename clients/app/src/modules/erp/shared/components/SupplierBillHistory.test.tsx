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
  useSupplierBills: mocks.useSupplierBills,
}));
vi.mock('../hooks/queries/useSupplierExpenses', () => ({
  useSupplierExpenses: mocks.useSupplierExpenses,
}));
vi.mock('../hooks/useErpCurrency', () => ({ useErpCurrency: () => 'USD' }));

beforeAll(async () => {
  await initTestI18n('en');
});

beforeEach(() => {
  vi.clearAllMocks();
});

describe('SupplierBillHistory', () => {
  it('lists the bills and the expenses paid to the supplier, newest first', () => {
    mocks.useSupplierBills.mockReturnValue({
      data: [{ id: 'b1', status: 'overdue', amount: 300, dueDate: '2026-11-15', currency: 'USD' }],
    });
    mocks.useSupplierExpenses.mockReturnValue({
      data: [
        {
          id: 'e1',
          description: 'Milk delivery',
          status: 'approved',
          amount: 42.5,
          currency: 'USD',
          expenseDate: '2026-12-02',
        },
      ],
    });

    render(<SupplierBillHistory supplier={{ id: '501' }} />);
    expect(mocks.useSupplierExpenses).toHaveBeenCalledWith('501');
    const toggle = screen.getByRole('button', { name: /History \(2\)/ });
    fireEvent.click(toggle);

    const rows = screen.getAllByRole('listitem');
    expect(rows[0]).toHaveTextContent('Milk delivery');
    expect(rows[0]).toHaveTextContent('Approved');
    expect(rows[0]).toHaveTextContent('$42.50');
    expect(rows[1]).toHaveTextContent('Bill');
    expect(rows[1]).toHaveTextContent('Overdue');
    expect(rows[1]).toHaveTextContent('$300.00');
  });

  it('shows the expenses alone when Finance bills cannot be read', () => {
    mocks.useSupplierBills.mockReturnValue({ data: null });
    mocks.useSupplierExpenses.mockReturnValue({
      data: [
        {
          id: 'e1',
          description: 'Ice',
          status: 'pending',
          amount: 5,
          currency: 'USD',
          expenseDate: '2026-12-02',
        },
      ],
    });

    render(<SupplierBillHistory supplier={{ id: '501' }} />);
    fireEvent.click(screen.getByRole('button', { name: /History \(1\)/ }));
    expect(screen.getByText('Ice')).toBeInTheDocument();
  });

  it('shows nothing rather than an empty history when Finance is out of reach', () => {
    mocks.useSupplierBills.mockReturnValue({ data: null });
    mocks.useSupplierExpenses.mockReturnValue({ data: null });

    const { container } = render(<SupplierBillHistory supplier={{ id: '501' }} />);
    expect(container).toBeEmptyDOMElement();
  });
});
