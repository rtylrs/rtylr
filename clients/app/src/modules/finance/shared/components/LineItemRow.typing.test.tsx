import React from 'react';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import LineItemRow, { type LineItem } from './LineItemRow';
import { initTestI18n } from '../testing/i18n';

let line: LineItem;
let seen: LineItem[] = [];
const Harness: React.FC<{ start: Partial<LineItem> }> = ({ start }) => {
  const [item, setItem] = React.useState<LineItem>({
    id: 'l1',
    description: 'Catering',
    quantity: 1,
    unitPrice: 10,
    taxRate: 11,
    ...start,
  });
  line = item;
  return (
    <table>
      <tbody>
        <LineItemRow
          lineNumber={1}
          item={item}
          onChange={(next) => {
            seen.push(next);
            setItem(next);
          }}
          onRemove={() => undefined}
        />
      </tbody>
    </table>
  );
};

const open = (start: Partial<LineItem> = {}) => {
  seen = [];
  render(<Harness start={start} />);
  return userEvent.setup();
};
const quantity = () => screen.getByLabelText('Qty');
const tax = () => screen.getByLabelText('Tax %');

beforeAll(async () => {
  await initTestI18n('en');
});

describe('typing over the quantity and tax of a line', () => {
  it.each([
    ['2', 2],
    ['0.5', 0.5],
    ['12', 12],
    ['٢', 2],
    ['٢٫٥', 2.5],
    ['۱۲', 12],
    ['1,5', 1.5],
    ['1.125', 1.125],
    ['1,234', 1234],
    ['1,234,567', 1234567],
    ['1.234.567', 1234567],
    ['1,234,567.5', 1234567.5],
    ['1 234', 1234],
    ['١٬٢٣٤٬٥٦٧', 1234567],
    ['0,125', 0.125],
    ['0.001', 0.001],
    ['5 kg', 5],
    ['5 kg.', 5],
    ['12.5,', 12.5],
  ])('clearing the quantity and typing %s gives %d', async (typed, expected) => {
    const user = open();
    await user.clear(quantity());
    expect(quantity()).toHaveValue('');
    await user.type(quantity(), typed);
    expect(quantity()).toHaveValue(typed);
    await user.tab();
    expect(line.quantity).toBe(expected);
    expect(quantity()).toHaveValue(String(expected));
  });

  it.each([
    ['5', 5],
    ['0', 0],
    ['٥٫٥', 5.5],
    ['7.5', 7.5],
    ['7,5 %', 7.5],
  ])('clearing the tax and typing %s gives %d', async (typed, expected) => {
    const user = open();
    await user.clear(tax());
    await user.type(tax(), typed);
    await user.tab();
    expect(line.taxRate).toBe(expected);
    expect(tax()).toHaveValue(String(expected));
  });

  it.each([
    '',
    '0',
    '-3',
    '.',
    'abc',
    '1,2,3',
    '1,500,00',
    '0.0001',
    '٠٫٠٠٠٤',
    '2 5',
    '2 x 5',
    '1e5',
    '1/2',
    '\u22123',
    '\u20133',
  ])('leaving "%s" as the quantity brings back the number the field had', async (typed) => {
    const user = open({ quantity: 12 });
    await user.type(quantity(), `{Backspace}{Backspace}${typed}`);
    await user.tab();
    expect(quantity()).toHaveValue('12');
    expect(line.quantity).toBe(12);
    expect(seen.every((item) => item.quantity > 0)).toBe(true);
  });

  it.each(['2 x 5', '1e5', '\u22123', '1,2,3'])('refuses %s pasted as a tax', async (pasted) => {
    const user = open();
    await user.clear(tax());
    await user.paste(pasted);
    expect(line.taxRate).toBe(11);
    await user.tab();
    expect(tax()).toHaveValue('11');
  });

  it('holds the number that will come back while the field is still empty', async () => {
    const user = open({ quantity: 12 });
    await user.type(quantity(), '{Backspace}{Backspace}');
    expect(quantity()).toHaveValue('');
    expect(line.quantity).toBe(12);
    expect(screen.getByText('$133.20')).toBeInTheDocument();
  });

  it('brings the tax back when it is left empty', async () => {
    const user = open();
    await user.clear(tax());
    await user.tab();
    expect(tax()).toHaveValue('11');
    expect(line.taxRate).toBe(11);
  });

  it('steps with the arrow keys and never down to a quantity of zero', async () => {
    const user = open();
    await user.type(quantity(), '{ArrowUp}{ArrowUp}{ArrowDown}');
    expect(line.quantity).toBe(2);
    await user.type(quantity(), '{ArrowDown}{ArrowDown}{ArrowDown}');
    expect(line.quantity).toBe(1);
    await user.type(tax(), '{ArrowUp}{ArrowUp}{ArrowUp}');
    expect(line.taxRate).toBe(11.3);
  });

  describe('in French', () => {
    afterEach(async () => {
      await initTestI18n('en');
    });

    it.each([
      ['1.125', 1.125],
      ['1,125', 1.125],
    ])('reads the quantity %s as a fraction, not as thousands', async (typed, expected) => {
      await initTestI18n('fr');
      const user = open();
      await user.clear(screen.getByLabelText('Qté'));
      await user.type(screen.getByLabelText('Qté'), typed);
      expect(line.quantity).toBe(expected);
    });
  });
});
