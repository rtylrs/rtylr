import { render, screen, fireEvent } from '@testing-library/react';
import { describe, it, expect, vi, beforeAll, afterEach } from 'vitest';
import LineItemRow, { LineItem } from './LineItemRow';
import { initTestI18n } from '../testing/i18n';
import { FINANCE_SETTINGS_DEFAULTS, useSettings } from '../lib/settings';

// i18next is not mocked here: the real locale files mean an assertion
// written in English also proves the key resolves (rtylr#1269).
beforeAll(async () => {
  await initTestI18n('en');
});

describe('LineItemRow', () => {
  const sampleItem: LineItem = {
    id: 'item-1',
    description: 'Web Development',
    quantity: 2,
    unitPrice: 150,
    taxRate: 10,
  };

  it('calculates total with tax correctly (2 * 150 = 300 + 10% = 330)', () => {
    render(
      <table>
        <tbody>
          <LineItemRow lineNumber={1} item={sampleItem} onChange={vi.fn()} onRemove={vi.fn()} />
        </tbody>
      </table>
    );
    expect(screen.getByDisplayValue('Web Development')).toBeInTheDocument();
    expect(screen.getByText('$330.00')).toBeInTheDocument();
  });

  it('invokes onChange when quantity or unit price changes', () => {
    const handleChange = vi.fn();
    render(
      <table>
        <tbody>
          <LineItemRow
            lineNumber={1}
            item={sampleItem}
            onChange={handleChange}
            onRemove={vi.fn()}
          />
        </tbody>
      </table>
    );

    const qtyInput = screen.getByDisplayValue('2');
    fireEvent.change(qtyInput, { target: { value: '3' } });
    expect(handleChange).toHaveBeenCalledWith({ ...sampleItem, quantity: 3 });
  });

  it('displays and edits unit prices in major currency units', () => {
    const handleChange = vi.fn();
    render(
      <table>
        <tbody>
          <LineItemRow
            lineNumber={1}
            item={sampleItem}
            onChange={handleChange}
            onRemove={vi.fn()}
          />
        </tbody>
      </table>
    );
    const price = screen.getByDisplayValue('150');
    fireEvent.change(price, { target: { value: '25.50' } });
    expect(handleChange).toHaveBeenCalledWith({ ...sampleItem, unitPrice: 25.5 });
  });

  it('invokes onRemove when trash button is clicked', () => {
    const handleRemove = vi.fn();
    render(
      <table>
        <tbody>
          <LineItemRow
            lineNumber={1}
            item={sampleItem}
            onChange={vi.fn()}
            onRemove={handleRemove}
          />
        </tbody>
      </table>
    );

    const removeBtn = screen.getByTitle('Remove line');
    fireEvent.click(removeBtn);
    expect(handleRemove).toHaveBeenCalled();
  });

  describe('names', () => {
    afterEach(async () => {
      await initTestI18n('en');
    });

    it.each([
      ['en', ['Description', 'Qty', 'Price', 'Tax %'], 'Remove line 3'],
      ['ar', ['الوصف', 'الكمية', 'السعر', 'الضريبة %'], 'حذف السطر 3'],
      ['fr', ['Description', 'Qté', 'Prix', 'TVA %'], 'Supprimer la ligne 3'],
    ])('names every field and the line that is removed in %s', async (lang, fields, remove) => {
      await initTestI18n(lang);
      render(
        <table>
          <tbody>
            <LineItemRow lineNumber={3} item={sampleItem} onChange={vi.fn()} onRemove={vi.fn()} />
          </tbody>
        </table>
      );
      const values = ['Web Development', '2', '150', '10'];
      fields.forEach((name, index) => {
        expect(screen.getByLabelText(name)).toHaveValue(values[index]);
      });
      expect(screen.getByRole('button', { name: remove })).toBeInTheDocument();
    });
  });

  describe('in a currency with three decimals', () => {
    afterEach(() => {
      useSettings.setState({ currency: FINANCE_SETTINGS_DEFAULTS.currency });
    });

    it('keeps the third decimal of a KWD unit price and total', () => {
      useSettings.setState({ currency: 'KWD' });
      const handleChange = vi.fn();
      const item = { ...sampleItem, quantity: 1, unitPrice: 1.5, taxRate: 0 };
      render(
        <table>
          <tbody>
            <LineItemRow lineNumber={1} item={item} onChange={handleChange} onRemove={vi.fn()} />
          </tbody>
        </table>
      );

      expect(screen.getByText(/KWD\s1\.500/)).toBeInTheDocument();
      fireEvent.change(screen.getByDisplayValue('1.5'), { target: { value: '1.235' } });
      expect(handleChange).toHaveBeenCalledWith({ ...item, unitPrice: 1.235 });
    });
  });
});
