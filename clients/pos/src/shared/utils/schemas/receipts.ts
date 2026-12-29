import { z } from 'zod';

function record(value: unknown): Record<string, unknown> | null {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return null;
  return value as Record<string, unknown>;
}

function text(value: unknown): string | undefined {
  if (typeof value === 'string') {
    const trimmed = value.trim();
    return trimmed || undefined;
  }
  if (typeof value === 'number' && Number.isFinite(value)) return String(value);
  return undefined;
}

function number(value: unknown): number {
  const parsed = Number(value);
  return Number.isFinite(parsed) ? parsed : 0;
}

const paymentEntrySchema = z.object({
  id: z.union([z.string(), z.number()]).transform(String),
  method: z.enum(['cash', 'card', 'gift_card', 'on_account', 'other']).catch('other'),
  amount: z.coerce.number().catch(0),
  reference: z.string().optional().nullable(),
  tipAmount: z.coerce.number().optional().nullable(),
  createdAt: z.string().default(() => new Date().toISOString()),
});

const optionalText = z.string().trim().nullish().transform((value) => value || undefined);

const receiptItemSchema = z.object({
  note: optionalText,
  name: z.string().default('Item'),
  qty: z.coerce.number().catch(1),
  price: z.coerce.number().catch(0),
});

const receiptObjectSchema = z.object({
  note: optionalText,
  deliveryAddress: optionalText,
  id: z.union([z.string(), z.number()]).transform(String),
  orderId: z.union([z.string(), z.number()]).transform(String),
  total: z.coerce.number().catch(0),
  customerName: z.string().optional().nullable(),
  emailed: z.boolean().optional().nullable(),
  printedAt: z.string().default(() => new Date().toISOString()),
  items: z.array(receiptItemSchema).default([]),
  payments: z.array(paymentEntrySchema).default([]),
  paymentStatus: z.enum(['unpaid', 'partial', 'paid', 'refunded']).optional().catch(undefined),
});

export const receiptSchema = z.preprocess((value) => {
  const raw = record(value);
  if (!raw) return value;

  const id = text(raw.id) ?? '';
  const printedAt = text(raw.printedAt ?? raw.printed_at ?? raw.paidAt ?? raw.paid_at);
  const total = number(raw.total);
  const paymentMethod = text(raw.paymentMethod ?? raw.payment_method);
  const paymentStatus = text(raw.paymentStatus ?? raw.payment_status);
  // An unpaid order still names cash, and the list does not say how much of a partly paid one is in.
  // Any other status, known or not, keeps the payment line as before.
  const settled = paymentStatus !== 'unpaid' && paymentStatus !== 'partial';
  const existingPayments = Array.isArray(raw.payments) ? raw.payments : undefined;

  return {
    ...raw,
    id,
    orderId:
      raw.orderId ??
      raw.order_id ??
      raw.orderNumber ??
      raw.order_number ??
      id,
    total,
    paymentStatus,
    customerName: raw.customerName ?? raw.customer_name,
    deliveryAddress: raw.deliveryAddress ?? raw.delivery_address,
    printedAt: printedAt ?? raw.printedAt,
    items: Array.isArray(raw.items) ? raw.items : [],
    payments:
      existingPayments ??
      (paymentMethod && settled
        ? [
            {
              id: `payment-${id}`,
              method: paymentMethod,
              amount: total,
              createdAt: printedAt ?? new Date().toISOString(),
            },
          ]
        : []),
  };
}, receiptObjectSchema);
