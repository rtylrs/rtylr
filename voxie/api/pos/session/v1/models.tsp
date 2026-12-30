import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace pos.session.v1;

/** Session is a POS register session. */
model Session {
  @encode(string)
  id: int64;

  /** owner_id identifies the tenant that owns the resource. */
  @encode(string)
  owner_id: int64;

  @encode(string)
  location_id?: int64;

  @encode(string)
  staff_id?: int64;

  opening_float: float64;
  closing_float: float64;
  total_sales: float64;

  /** status is the current lifecycle state. */
  status: string;

  opened_at: string;
  closed_at?: string;

  /** created_at is when the record was created. */
  created_at: string;
}

/** CurrentSession is the active open register session for the requesting staff member. */
model CurrentSession {
  @encode(string)
  id: int64;

  @encode(string)
  location_id?: int64;

  /** opened_at is when the drawer was opened, so a till that finds it open can say how old it is. */
  opened_at?: string;
}

model GetSessionRequest {
  @minValueExclusive(0)
  @encode(string)
  id: int64;
}

model GetSessionResponse {
  session: Session;
}

model GetCurrentSessionRequest {}

model GetCurrentSessionResponse {
  /** Always present, including when no session is open. */
  has_open_session: boolean;

  /** Present only when has_open_session is true. */
  session?: CurrentSession;
}

model ListSessionsRequest {}

model ListSessionsResponse {
  sessions: Session[];
}

model OpenSessionRequest {
  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  location_id?: int64;

  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  staff_id?: int64;

  @Onkt.required
  @minValue(0)
  opening_float?: float64;
}

model OpenSessionResponse {
  @encode(string)
  session_id: int64;

  message: string;
}

model CloseSessionRequest {
  /** closing_float is the cash counted in the session's own currency. */
  @Onkt.required
  @minValue(0)
  closing_float?: float64;

  @minValueExclusive(0)
  @encode(string)
  id: int64;

  /** counts is the cash counted in every other currency the drawer holds. A currency left out is recorded as not counted. */
  @maxItems(200)
  counts?: CurrencyCount[];
}

/** Requires X-Business-Id and the original drawer identity even when replaying a close. */
model BoundCloseSessionRequest {
  ...CloseSessionRequest;

  /** verified_current can close the only open drawer. closed_only can only replay a recorded close. */
  @Onkt.required
  @pattern("^(verified_current|closed_only)$")
  mode?: string;

  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  expected_staff_id?: int64;

  /** True only for a drawer opened without a location. */
  @Onkt.required
  locationless?: boolean;

  /** Required exactly when locationless is false. */
  @minValueExclusive(0)
  @encode(string)
  expected_location_id?: int64;

  /** The register the drawer is closed on, so its History can show the counts. */
  @minValueExclusive(0)
  @encode(string)
  terminal_id?: int64;
}

/** CurrencyCount is the cash counted in one currency at close. */
model CurrencyCount {
  @maxLength(10)
  currency: string;

  /** counted may carry no more decimals than the currency takes. */
  @minValue(0)
  counted: float64;
}

model CloseSessionResponse {
  message: string;

  /** True when the session was already closed and its original counts were retained. */
  replayed?: boolean;

  /** counts is what the close recorded per currency, the session's own first. */
  counts?: CloseCurrencyCount[];
}

/** CloseCurrencyCount is one currency of a close: what the drawer should have held, what was counted and the difference. */
model CloseCurrencyCount {
  currency: string;
  expected: float64;

  /** counted and difference are absent for a currency that was not counted. */
  counted?: float64;

  /** difference is counted less expected: negative when the drawer is short. */
  difference?: float64;
}

model GetSessionCashRequest {
  @minValueExclusive(0)
  @encode(string)
  id: int64;
}

/**
 * SessionCash is the cash one register session handled. Every amount counts
 * this session only, never other registers or the calendar day.
 */
model SessionCash {
  /** currency is the session's own: the location's currency, otherwise the business base currency. Every amount below is in it. */
  currency?: string;

  opening_float: float64;

  /** cash_sales includes cash orders later refunded; their refunds are in cash_refunds. */
  cash_sales: float64;

  /** cash_refunds covers refunds on cash orders only; card refunds go back to the card. */
  cash_refunds: float64;

  drops: float64;
  paid_ins: float64;
  paid_outs: float64;

  /** swaps_in is this currency coming into the drawer from currency swaps. */
  swaps_in?: float64;

  /** swaps_out is this currency leaving the drawer in currency swaps. */
  swaps_out?: float64;

  /** expected_cash is opening_float + cash_sales + paid_ins + swaps_in - cash_refunds - drops - paid_outs - swaps_out. */
  expected_cash: float64;

  /** other_currencies is the drawer's cash in any other currency, from Register entries only: sales are always in the session's currency. */
  other_currencies?: DrawerCurrencyCash[];
  /** Open-session Register totals, omitted when empty or unavailable. Excludes voids, sales and refunds. */
  movement_totals?: SessionMovementTotal[];
}

model SessionMovementTotal {
  currency: string;
  kind: string;
  payment_method: string;
  /** Exact decimal in the recorded currency, without conversion. */
  amount: string;
}

/** DrawerCurrencyCash is what one extra currency moved into and out of the drawer. */
model DrawerCurrencyCash {
  currency: string;

  /** cash_in includes this currency coming in from currency swaps. */
  cash_in: float64;

  /** cash_out includes this currency going out in currency swaps. */
  cash_out: float64;

  /** expected_cash is cash_in - cash_out. */
  expected_cash: float64;
}

model GetSessionCashResponse {
  cash: SessionCash;
}

/** Currency precision for a physical drawer count. */
model SessionCountCurrency {
  currency: string;
  minor_units: int32;
}

model GetSessionCountCurrenciesRequest {
  @minValueExclusive(0)
  @encode(string)
  id: int64;
}

/** The open drawer's currencies without balances or expected amounts. */
model GetSessionCountCurrenciesResponse {
  base_currency: SessionCountCurrency;
  other_currencies: SessionCountCurrency[];
}
