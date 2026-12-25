import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace finance.settings.v1;

/** FinanceSettings are the Finance defaults one business shares with every member and browser. */
model FinanceSettings {
  /** Name at the top of invoices. Before the first save, the business name. */
  company_name: string;

  /** Email under the company name on invoices. Empty when not set. */
  billing_email: string;

  /** Colour of invoice headings and rules, as #rrggbb. */
  brand_color: string;

  /**
   * Start of every new invoice number, including invoices made from quotes and
   * POS on-account sales: numbers read PREFIX-YEAR-0001. Each prefix keeps its
   * own count per year, so a new prefix starts at 0001 and a previous one
   * continues where it stopped. INV until the business saves another.
   */
  invoice_prefix: string;

  /** Notes a new invoice starts with. */
  invoice_notes: string;

  /** The business base currency. Every Finance total is in it. Read only here. */
  currency: string;

  /** Rate of the business's default tax, set on the Tax page. 0 when there is none. */
  default_tax_rate: float64;

  /** False until someone saves Finance settings for the business. */
  saved: boolean;

  /** When the settings were last saved. Absent before the first save. */
  updated_at?: string;
}

model GetFinanceSettingsRequest {}

model UpdateFinanceSettingsRequest {
  @maxLength(255)
  company_name: string;

  /** Empty, or an email address. */
  @maxLength(255)
  billing_email: string;

  @Onkt.required
  @pattern("^#[0-9A-Fa-f]{6}$")
  brand_color: string;

  /** Letters, digits, hyphens, slashes or underscores, starting with a letter or digit. */
  @Onkt.required
  @pattern("^[A-Za-z0-9][A-Za-z0-9/_-]{0,15}$")
  invoice_prefix: string;

  @maxLength(2000)
  invoice_notes: string;
}
