import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace pos.customer_statement.v1;

/** StatementLine is one thing that changed what a customer owes: something put on their account, money they paid or left, or store credit they used. */
model StatementLine {
  /** date is the day it happened, as YYYY-MM-DD. */
  date: string;

  /** kind is "order" for a POS order put on account, "invoice" for any other invoice, "payment" for money paid, "deposit" for money left for later, "credit_used" for store credit spent, "reversal" for an earlier credit change undone, and "credit_change" for any other change to store credit. */
  kind: string;

  /** number is the order or invoice number the line is about; empty when it is about neither. */
  number: string;

  /** cancelled is true for an order or invoice that was cancelled after it received money. Its amount is the money it received, so it owes nothing. */
  cancelled: boolean;

  /** method is how the money was paid, such as "cash", "card", "whish" or "omt"; empty when no money changed hands or the method is not known. */
  method: string;

  /** amount is the change as an exact signed decimal string: above zero adds to what the customer owes, below zero takes from it. */
  amount: string;

  /** balance is what the customer owed once this line was counted; below zero means the business holds their money. */
  balance: string;
}

/** CurrencyStatement is a customer's statement in one currency. Currencies are never added together. */
model CurrencyStatement {
  currency: string;

  /** opening_balance is the balance before the first day of the period. */
  opening_balance: string;

  /** closing_balance is the opening balance plus every line; it always equals owed less store_credit. */
  closing_balance: string;

  /** owed is what the customer's invoices still had due at the end of the period. */
  owed: string;

  /** store_credit is what the business held for the customer at the end of the period. */
  store_credit: string;

  lines: StatementLine[];
}

model GetCustomerStatementRequest {
  /** location_id is the till's location; Use the Register is checked there. */
  @Onkt.required
  @minValueExclusive(0)
  @query("location_id")
  @encode(string)
  location_id: int64;

  /** customer_id is the customer the cashier picked. */
  @Onkt.required
  @minValueExclusive(0)
  @query("customer_id")
  @encode(string)
  customer_id: int64;

  /** from is the first day of the period, as YYYY-MM-DD. */
  @Onkt.required
  @query("from")
  from: string;

  /** to is the last day of the period, as YYYY-MM-DD. Leave it out for everything up to now. */
  @query("to")
  to?: string;
}

model GetCustomerStatementResponse {
  customer_name: string;

  /** customer_phone is where the statement can be sent; empty when none is on file. */
  customer_phone: string;

  /** statements has one entry per currency the customer has a balance or a line in. */
  statements: CurrencyStatement[];
}
