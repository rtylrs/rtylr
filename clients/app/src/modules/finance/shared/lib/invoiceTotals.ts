// Invoice totals exactly as the server prices a saved invoice
// (services/onion/contexts/finance-invoices/src/domain/draft.rs, `price`), so
// the preview shows the numbers the invoice is saved with. Keep the two in step.

export interface InvoiceLineInput {
  quantity: number;
  unitPrice: number;
  taxRate: number;
  discountPct?: number;
}

export interface InvoiceTotalsInput {
  items: InvoiceLineInput[];
  discountType: 'fixed' | 'percentage';
  discountValue: number;
  /** Invoice-level rate. The Portal leaves it at 0: each line carries its own. */
  taxRate: number;
}

export interface InvoiceTotals {
  subtotal: number;
  discount: number;
  taxable: number;
  tax: number;
  total: number;
  /** Per line, in input order: the base after its share of the invoice discount. */
  lineTaxable: number[];
  lineTax: number[];
  lineTotal: number[];
}

/** Whole cents, halves away from zero, like Rust's `f64::round`. */
export function roundCents(n: number): number {
  return (n < 0 ? -Math.round(-n * 100) : Math.round(n * 100)) / 100;
}

const sum = (values: number[]): number => values.reduce((acc, v) => acc + v, 0);

export function priceInvoice({
  items,
  discountType,
  discountValue,
  taxRate,
}: InvoiceTotalsInput): InvoiceTotals {
  const bases = items.map((item) => {
    const gross = item.quantity * item.unitPrice;
    return roundCents(gross - gross * ((item.discountPct ?? 0) / 100));
  });
  const subtotal = roundCents(sum(bases));
  const discount = roundCents(
    discountType === 'percentage' ? subtotal * (discountValue / 100) : discountValue
  );
  const taxable = roundCents(subtotal - discount);
  if (subtotal > 0) {
    for (let i = 0; i < bases.length; i++) bases[i] = roundCents((bases[i] * taxable) / subtotal);
    // Each residual cent goes to the largest base, the first one on ties.
    for (let pass = 0; pass <= 2 * bases.length; pass++) {
      const diff = roundCents(taxable - sum(bases));
      if (diff === 0) break;
      let largest = 0;
      for (let i = 1; i < bases.length; i++) if (bases[i] > bases[largest]) largest = i;
      bases[largest] = roundCents(bases[largest] + Math.sign(diff) * 0.01);
    }
  }
  const lineTax = items.map((item, i) => roundCents((bases[i] * item.taxRate) / 100));
  const tax = roundCents(sum(lineTax) + roundCents((taxable * taxRate) / 100));
  return {
    subtotal,
    discount,
    taxable,
    tax,
    total: roundCents(taxable + tax),
    lineTaxable: bases,
    lineTax,
    lineTotal: bases.map((base, i) => roundCents(base + lineTax[i])),
  };
}
