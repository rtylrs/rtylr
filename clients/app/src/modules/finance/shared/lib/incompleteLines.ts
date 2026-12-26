import type { InvoiceItem } from '@voxire/voxie/finance/invoices/v1/types';

export interface IncompleteLine {
  /** Its place on the invoice, from 1. */
  number: number;
  description: string;
  missing: 'description' | 'price' | 'both';
}

/** The lines of a saved invoice without a description or without a price above 0. */
export function incompleteLines(
  items: readonly Pick<InvoiceItem, 'description' | 'unitPrice'>[] = []
): IncompleteLine[] {
  return items.flatMap((item, index) => {
    const description = item.description?.trim() ?? '';
    const priced = (item.unitPrice ?? 0) > 0;
    if (description && priced) return [];
    const missing = description ? 'price' : priced ? 'description' : 'both';
    return [{ number: index + 1, description, missing }];
  });
}
