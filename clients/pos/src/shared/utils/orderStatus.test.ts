import { describe, it, expect } from 'vitest';
import {
  orderStatusLabel,
  isOrderEditable,
  isOrderFinalized,
  isRefundable,
  refundRefusal,
  isVoidable,
  orderStatusColor,
} from './orderStatus';
import type { OrderStatus } from '../types/pos';
import i18n, { switchLanguage } from '../../test/i18n';

const STATUSES: readonly OrderStatus[] = [
  'pending', 'confirmed', 'preparing', 'open', 'sent', 'ready',
  'served', 'paid', 'cancelled', 'voided', 'refunded', 'held',
];
const t = (key: string): string => i18n.t(key);

describe('orderStatusLabel', () => {
  it('labels statuses in English', () => {
    expect(orderStatusLabel('open', t)).toBe('Open');
    expect(orderStatusLabel('sent', t)).toBe('Submitted');
    expect(orderStatusLabel('ready', t)).toBe('Ready');
    expect(orderStatusLabel('paid', t)).toBe('Paid');
    expect(orderStatusLabel('voided', t)).toBe('Voided');
    expect(orderStatusLabel('refunded', t)).toBe('Refunded');
  });

  it("labels statuses in the cashier's language", async () => {
    await switchLanguage('ar');
    expect(orderStatusLabel('paid', t)).toBe('مدفوع');
    await switchLanguage('fr');
    expect(orderStatusLabel('held', t)).toBe('En attente');
  });

  it('has a translated label for every status in every language', async () => {
    for (const lang of ['en', 'fr', 'ar'] as const) {
      await switchLanguage(lang);
      for (const status of STATUSES) {
        const label = orderStatusLabel(status, t);
        expect(label, `${lang} ${status}`).not.toMatch(/^orderStatus\./);
        expect(label, `${lang} ${status}`).not.toBe(status);
      }
    }
  });
});

describe('isOrderEditable', () => {
  it('returns true for open orders', () => {
    expect(isOrderEditable('open')).toBe(true);
  });

  it('returns true for sent orders', () => {
    expect(isOrderEditable('sent')).toBe(true);
  });

  it('returns false for paid orders', () => {
    expect(isOrderEditable('paid')).toBe(false);
  });

  it('returns false for voided orders', () => {
    expect(isOrderEditable('voided')).toBe(false);
  });

  it('returns false for refunded orders', () => {
    expect(isOrderEditable('refunded')).toBe(false);
  });
});

describe('isOrderFinalized', () => {
  it('returns true for paid orders', () => {
    expect(isOrderFinalized('paid')).toBe(true);
  });

  it('returns true for voided orders', () => {
    expect(isOrderFinalized('voided')).toBe(true);
  });

  it('returns true for refunded orders', () => {
    expect(isOrderFinalized('refunded')).toBe(true);
  });

  it('returns false for open orders', () => {
    expect(isOrderFinalized('open')).toBe(false);
  });

  it('returns false for sent orders', () => {
    expect(isOrderFinalized('sent')).toBe(false);
  });
});

describe('refundRefusal and isRefundable', () => {
  it.each([
    ['a paid order', 'paid', 'paid', 'cash', null, true],
    ['a paid order still in the kitchen', 'preparing', 'paid', 'card', null, true],
    ['an order refunded in full', 'refunded', 'refunded', 'cash', null, false],
    ['an open order', 'open', 'unpaid', undefined, 'notPaid', false],
    ['an order paid in part', 'open', 'partial', 'cash', 'notPaid', false],
    ['an order without a payment status', 'paid', undefined, 'cash', 'notPaid', false],
    ['an order on account', 'paid', 'paid', 'on_account', 'onAccount', false],
    ['a voided order', 'voided', 'paid', 'cash', 'reversed', false],
    ['a cancelled order', 'cancelled', 'paid', 'card', 'reversed', false],
  ] as const)('reads %s', (_name, status, paymentStatus, paymentMethod, refusal, refundable) => {
    const order = { status, paymentStatus, paymentMethod };
    expect(refundRefusal(order)).toBe(refusal);
    expect(isRefundable(order)).toBe(refundable);
  });
});

describe('isVoidable', () => {
  it('returns true for open orders', () => {
    expect(isVoidable('open')).toBe(true);
  });

  it('returns true for sent orders', () => {
    expect(isVoidable('sent')).toBe(true);
  });

  it('returns false for paid orders', () => {
    expect(isVoidable('paid')).toBe(false);
  });

  it('returns false for voided orders', () => {
    expect(isVoidable('voided')).toBe(false);
  });
});

describe('orderStatusColor', () => {
  it('returns green for paid', () => {
    expect(orderStatusColor('paid')).toBe('green');
  });

  it('returns blue for open', () => {
    expect(orderStatusColor('open')).toBe('blue');
  });

  it('returns yellow for sent', () => {
    expect(orderStatusColor('sent')).toBe('yellow');
  });

  it('returns yellow for ready', () => {
    expect(orderStatusColor('ready')).toBe('yellow');
  });

  it('returns red for voided', () => {
    expect(orderStatusColor('voided')).toBe('red');
  });

  it('returns red for refunded', () => {
    expect(orderStatusColor('refunded')).toBe('red');
  });
});
