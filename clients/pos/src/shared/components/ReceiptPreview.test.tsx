import { cleanup, render, screen, within } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import type { Receipt } from '../types/pos';
import { switchLanguage } from '../../test/i18n';
import ReceiptPreview from './ReceiptPreview';

const receipt: Receipt = {
  id: '1',
  orderId: 'ORD-20261217-0001',
  total: 4.5,
  printedAt: '2026-12-17T16:30:00Z',
  items: [{ name: 'Espresso', qty: 1, price: 4.5 }],
  payments: [],
};

const isBefore = (a: Element, b: Element): boolean =>
  Boolean(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING);

describe('ReceiptPreview notes', () => {
  afterEach(cleanup);

  it('frames the order note between the order number and the items', () => {
    render(<ReceiptPreview receipt={{ ...receipt, note: 'Ring twice\nبدون مكسرات' }} />);

    const note = screen.getByRole('note');
    expect(note.textContent).toBe('ORDER NOTERing twice\nبدون مكسرات');
    expect(isBefore(screen.getByText(/^Order #/), note)).toBe(true);
    expect(isBefore(note, screen.getByText(/Espresso/))).toBe(true);
  });

  it('puts an item note under its item, and the address after the items', () => {
    render(
      <ReceiptPreview
        receipt={{
          ...receipt,
          items: [{ ...receipt.items[0], note: 'no sugar' }],
          deliveryAddress: '12 Hamra Street',
        }}
      />
    );

    const itemNote = screen.getByText('no sugar');
    expect(within(itemNote.parentElement!).getByText('>>')).toBeTruthy();
    expect(isBefore(itemNote, screen.getByText('12 Hamra Street'))).toBe(true);
    expect(screen.getByText('Delivery address:')).toBeTruthy();
    expect(screen.queryByRole('note')).toBeNull();
  });

  it.each([
    ['fr', 'NOTE DE COMMANDE', 'Adresse de livraison'],
    ['ar', 'ملاحظة الطلب', 'عنوان التوصيل'],
  ] as const)('localizes the note and address in %s', async (lang, heading, label) => {
    await switchLanguage(lang);
    render(
      <ReceiptPreview
        receipt={{ ...receipt, note: 'Ring twice', deliveryAddress: '12 Hamra Street' }}
      />
    );
    expect(within(screen.getByRole('note')).getByText(heading)).toBeTruthy();
    expect(screen.getByText('12 Hamra Street').parentElement?.textContent).toContain(label);
  });

  it('shows nothing extra without notes', () => {
    const { container } = render(<ReceiptPreview receipt={receipt} />);

    expect(screen.queryByRole('note')).toBeNull();
    expect(container.textContent).not.toContain('>>');
  });
});
