import { describe, expect, it } from 'vitest';
import { priceInvoice, roundCents } from './invoiceTotals';

// The same cases as the server's domain::draft tests, with the same expected
// numbers, so the preview and the saved invoice cannot drift apart unnoticed.
const line = (quantity: number, unitPrice: number, taxRate: number) => ({
  quantity,
  unitPrice,
  taxRate,
});

describe('priceInvoice', () => {
  it('charges line tax once, on the discounted base', () => {
    expect(
      priceInvoice({
        items: [line(1, 100, 8.5)],
        discountType: 'fixed',
        discountValue: 0,
        taxRate: 0,
      })
    ).toMatchObject({ subtotal: 100, discount: 0, tax: 8.5, total: 108.5, lineTotal: [108.5] });
    expect(
      priceInvoice({
        items: [line(1, 100, 8.5)],
        discountType: 'percentage',
        discountValue: 10,
        taxRate: 0,
      })
    ).toMatchObject({ subtotal: 100, discount: 10, tax: 7.65, total: 97.65, lineTotal: [97.65] });
  });

  it('shares a fixed discount across lines and gives the leftover cent to the largest', () => {
    expect(
      priceInvoice({
        items: [line(3, 19.99, 11), line(1, 250, 11), line(2, 12.5, 0)],
        discountType: 'fixed',
        discountValue: 15,
        taxRate: 0,
      })
    ).toEqual({
      subtotal: 334.97,
      discount: 15,
      taxable: 319.97,
      tax: 32.57,
      total: 352.54,
      lineTaxable: [57.28, 238.81, 23.88],
      lineTax: [6.3, 26.27, 0],
      lineTotal: [63.58, 265.08, 23.88],
    });
  });

  it('handles zero tax and an invoice-level rate', () => {
    expect(
      priceInvoice({
        items: [line(2, 49.99, 0)],
        discountType: 'fixed',
        discountValue: 0,
        taxRate: 0,
      })
    ).toMatchObject({ subtotal: 99.98, tax: 0, total: 99.98 });
    expect(
      priceInvoice({
        items: [line(1, 100, 0)],
        discountType: 'fixed',
        discountValue: 0,
        taxRate: 11,
      })
    ).toMatchObject({ subtotal: 100, tax: 11, total: 111, lineTotal: [100] });
  });

  it('keeps Lebanese pound amounts exact', () => {
    expect(
      priceInvoice({
        items: [line(3, 1_250_000, 11)],
        discountType: 'fixed',
        discountValue: 100_000,
        taxRate: 0,
      })
    ).toMatchObject({
      subtotal: 3_750_000,
      discount: 100_000,
      tax: 401_500,
      total: 4_051_500,
      lineTotal: [4_051_500],
    });
    expect(
      priceInvoice({
        items: [line(2, 450_000, 11), line(1, 89_500, 0)],
        discountType: 'percentage',
        discountValue: 5,
        taxRate: 0,
      })
    ).toMatchObject({
      subtotal: 989_500,
      discount: 49_475,
      tax: 94_050,
      total: 1_034_075,
      lineTotal: [949_050, 85_025],
    });
  });

  it('rounds halves away from zero', () => {
    expect(roundCents(0.125)).toBe(0.13);
    expect(roundCents(-0.125)).toBe(-0.13);
    expect(roundCents(1.005)).toBe(1);
  });
});
