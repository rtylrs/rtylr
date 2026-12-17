import { createOneKitClient } from '@voxire/api';
import { CustomerStatementServiceClient } from '@voxire/voxie/pos/customer_statement/v1/client';
import type { GetCustomerStatementResponse } from '@voxire/voxie/pos/customer_statement/v1/types';
import { OPERATOR_TOKEN_HEADER } from '../../shared/services/api/operatorToken';

const statementClient = createOneKitClient(CustomerStatementServiceClient, 'pos');

export const STATEMENT_KINDS = [
  'order',
  'invoice',
  'payment',
  'deposit',
  'credit_used',
  'reversal',
  'credit_change',
] as const;
export type StatementKind = (typeof STATEMENT_KINDS)[number];

export const STATEMENT_METHODS = [
  'cash',
  'card',
  'whish',
  'omt',
  'bank_transfer',
  'cheque',
  'online',
  'other',
] as const;
export type StatementMethod = (typeof STATEMENT_METHODS)[number];

export interface StatementLine {
  /** Calendar day, YYYY-MM-DD. */
  date: string;
  kind: StatementKind;
  number: string | null;
  method: StatementMethod | null;
  /** An order or invoice cancelled after it received money, which is its amount. */
  cancelled: boolean;
  /** Above zero adds to what the customer owes, below zero takes from it. */
  amount: number;
  balance: number;
}

/** One currency's account. A balance below zero is money held for the customer. */
export interface CurrencyStatement {
  currency: string;
  opening: number;
  closing: number;
  owed: number;
  storeCredit: number;
  lines: StatementLine[];
}

export interface CustomerStatement {
  name: string;
  phone: string | null;
  statements: CurrencyStatement[];
}

export interface StatementQuery {
  locationId: number;
  customerId: string;
  from: string;
  /** Leave empty for everything up to now. */
  to: string;
  operatorToken: string | null;
}

function oneOf<T extends string>(values: readonly T[], value: string | undefined): T | null {
  return values.find((known) => known === value) ?? null;
}

/** A money string from the server. One that does not read must never pass for zero. */
function amount(value: string | undefined): number {
  const read = value ? Number(value) : Number.NaN;
  if (!Number.isFinite(read)) throw new Error(`Unreadable statement amount: ${value ?? 'missing'}`);
  return read;
}

export function toCustomerStatement(res: GetCustomerStatementResponse): CustomerStatement {
  return {
    name: res.customerName?.trim() ?? '',
    phone: res.customerPhone?.trim() || null,
    statements: (res.statements ?? []).map((statement) => ({
      currency: statement.currency ?? '',
      opening: amount(statement.openingBalance),
      closing: amount(statement.closingBalance),
      owed: amount(statement.owed),
      storeCredit: amount(statement.storeCredit),
      lines: (statement.lines ?? []).map((line) => ({
        date: line.date ?? '',
        kind: oneOf(STATEMENT_KINDS, line.kind) ?? 'credit_change',
        number: line.number || null,
        method: oneOf(STATEMENT_METHODS, line.method),
        cancelled: line.cancelled ?? false,
        amount: amount(line.amount),
        balance: amount(line.balance),
      })),
    })),
  };
}

export async function fetchCustomerStatement(query: StatementQuery): Promise<CustomerStatement> {
  const res = await statementClient.getCustomerStatement(
    {
      locationId: String(query.locationId),
      customerId: query.customerId,
      from: query.from,
      to: query.to || undefined,
    },
    {
      headers: query.operatorToken ? { [OPERATOR_TOKEN_HEADER]: query.operatorToken } : undefined,
    }
  );
  return toCustomerStatement(res);
}
