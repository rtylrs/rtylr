import { createOneKitClient } from "@voxire/api";
import { SessionServiceClient } from "@voxire/voxie/pos/session/v1/client";
import { closeIdentity } from "./closeIdentity";
import { NoOpenRegisterSessionError, resolveOpenSessionId } from "./closeSessionWorkflow";
import { useTillCurrencyStore } from "../../shared/stores/tillCurrencyStore";

const sessionClient = createOneKitClient(SessionServiceClient, "pos");

/**
 * The cash this register's open session handled, as the server counts it.
 * Close Session and Day Summary both show `expectedCash` from here, so they
 * always agree, and neither counts another register's sales.
 */
export interface SessionCashFigures {
  /** The session's own currency: the location's, otherwise the business base. */
  currency?: string;
  openingFloat: number;
  cashSales: number;
  cashRefunds: number;
  drops: number;
  paidIns: number;
  paidOuts: number;
  expectedCash: number;
  /** Cash in any other currency, from Register entries only. */
  otherCurrencies: OtherCurrencyCash[];
}

/** What one extra currency moved into and out of the drawer. */
export interface OtherCurrencyCash {
  currency: string;
  cashIn: number;
  cashOut: number;
  expectedCash: number;
}

function amount(value: number | undefined): number {
  return typeof value === "number" && Number.isFinite(value) ? value : 0;
}

/** Reads the open session's cash from the server. Throws when it cannot. */
export async function fetchSessionCash(
  resolveSessionId: () => Promise<number> = resolveOpenSessionId,
): Promise<SessionCashFigures> {
  const sessionId = await resolveSessionId();
  return fetchSessionCashForId(sessionId);
}

export async function fetchSessionCashForId(
  sessionId: number,
  origin?: string,
): Promise<SessionCashFigures> {
  const res = await sessionClient.getSessionCash({ id: String(sessionId) });
  if (origin !== undefined && origin !== closeIdentity()) throw new NoOpenRegisterSessionError();
  const cash = res.cash;
  const currency = cash?.currency?.trim().toUpperCase();
  // Remember the drawer's currency for when the session can no longer be
  // read: after it closes, or offline. Day Summary shows its amounts in it.
  if (currency) useTillCurrencyStore.getState().setDrawerCurrency(currency);
  return {
    ...(currency ? { currency } : {}),
    openingFloat: amount(cash?.openingFloat),
    cashSales: amount(cash?.cashSales),
    cashRefunds: amount(cash?.cashRefunds),
    drops: amount(cash?.drops),
    paidIns: amount(cash?.paidIns),
    paidOuts: amount(cash?.paidOuts),
    expectedCash: amount(cash?.expectedCash),
    otherCurrencies: (cash?.otherCurrencies ?? [])
      .filter((other) => Boolean(other.currency?.trim()))
      .map((other) => ({
        currency: (other.currency ?? "").trim().toUpperCase(),
        cashIn: amount(other.cashIn),
        cashOut: amount(other.cashOut),
        expectedCash: amount(other.expectedCash),
      })),
  };
}
