import React from 'react';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import SupplierPicker from './SupplierPicker';
import { useRegisterSupplierStore } from '../../../shared/stores/registerSupplierStore';

const typeSupplier = (text: string): void => {
  fireEvent.change(screen.getByLabelText('Supplier'), { target: { value: text } });
};

describe('SupplierPicker', () => {
  beforeEach(() => {
    useRegisterSupplierStore.setState({ suppliers: [] });
  });
  afterEach(cleanup);

  it('shows the supplier with exactly the typed name even when eight other names hold it', () => {
    const onChange = vi.fn();
    useRegisterSupplierStore.setState({
      suppliers: [
        ...Array.from({ length: 8 }, (_, i) => ({ id: String(i + 1), name: `Abu Ali ${i + 1}`, phone: '' })),
        { id: '9', name: 'Ali', phone: '' },
      ],
    });
    render(<SupplierPicker value={null} onChange={onChange} />);

    typeSupplier('ali');

    const options = screen.getAllByRole('button');
    expect(options).toHaveLength(8);
    expect(options[0].textContent).toBe('Ali');
    expect(screen.queryByRole('button', { name: /^Add/ })).toBeNull();
    fireEvent.click(options[0]);
    expect(onChange).toHaveBeenCalledWith({ id: '9', name: 'Ali' });
  });

  it('finds a phone stored with spaces from the number typed without them, and does not offer to add it', () => {
    const onChange = vi.fn();
    useRegisterSupplierStore.setState({
      suppliers: [{ id: '1', name: 'Abu Ali Dairy', phone: '03 111 222' }],
    });
    render(<SupplierPicker value={null} onChange={onChange} />);

    typeSupplier('03111222');

    expect(screen.getByRole('button', { name: /Abu Ali Dairy/ })).toBeTruthy();
    expect(screen.queryByRole('button', { name: /^Add/ })).toBeNull();
  });

  it('still offers to add a new name that only part of a phone matches', () => {
    useRegisterSupplierStore.setState({
      suppliers: [{ id: '1', name: 'Abu Ali Dairy', phone: '03 111 222' }],
    });
    render(<SupplierPicker value={null} onChange={vi.fn()} />);

    typeSupplier('Bekaa Bakery');

    expect(screen.getByRole('button', { name: 'Add “Bekaa Bakery”' })).toBeTruthy();
  });
});
