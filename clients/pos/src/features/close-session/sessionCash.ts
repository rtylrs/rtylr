import { rememberCashAccess } from "../open-session/drawerAccess";
import type { SessionCash } from "@voxire/voxie/pos/session/v1/types";
import type { MovementTotal } from "../../shared/types/pos";
import { useCashDrawerStore } from "../../shared/stores/cashDrawerStore";
import { useRegisterSessionStore } from "../../shared/stores/registerSessionStore";
import { isServerFault } from "../../shared/utils/errorClassify";
import { createOneKitClient } from "@voxire/api";
import { SessionServiceClient } from "@voxire/voxie/pos/session/v1/client";
import { closeIdentity, drawerOwner, subscribeCloseIdentity, trustedSessionId } from "./closeIdentity";
import { CloseIdentityError, InvalidCurrentSessionError, lostDrawerConnection, resolveViewedSessionId } from "./closeSessionWorkflow";
import { useTillCurrencyStore } from "../../shared/stores/tillCurrencyStore";

const sessionClient = createOneKitClient(SessionServiceClient, "pos");

/**
 * The cash this register's open session handled, as the server counts it.
 * Close Session and Day Summary both show `expectedCash` from here, so they
 * always agree, and neither counts another register's sales.
 */
export interface SessionCashFigures {
  movementTotals?: MovementTotal[];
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

let latestRead = 0;

export async function fetchSessionCash(
  resolveSessionId: () => Promise<number> = resolveViewedSessionId,
): Promise<SessionCashFigures> {
  return readCash(resolveSessionId, closeIdentity());
}

export function fetchSessionCashForId(sessionId: number, origin: string): Promise<SessionCashFigures> {
  return readCash(async () => sessionId, origin);
}

async function readCash(resolve: () => Promise<number>, origin: string): Promise<SessionCashFigures> {
  const request = ++latestRead;
  const stop = subscribeCloseIdentity();
  const { cashRevision } = useRegisterSessionStore.getState();
  const current = () => origin === closeIdentity() && drawerOwner() && request === latestRead &&
    cashRevision === useRegisterSessionStore.getState().cashRevision;
  const recordAccess = (cashReadable: boolean, currency?: string) => {
    const drawer = useCashDrawerStore.getState();
    if (drawer.sessionId && drawer.sessionId === trustedSessionId() && drawer.scope?.sessionId === drawer.sessionId) {
      rememberCashAccess(drawer.scope, currency);
      if (drawer.cashReadable !== cashReadable) useCashDrawerStore.setState({ cashReadable });
    }
  };
  try {
    const sessionId = await resolve();
    if (!current()) throw new CloseIdentityError();
    const { cash } = await sessionClient.getSessionCash({ id: String(sessionId) });
    if (!current()) throw new CloseIdentityError();
    const activeId = useRegisterSessionStore.getState().activeSession?.id;
    if (activeId && activeId !== sessionId) throw new CloseIdentityError();
    // Rust omits numeric zeros, including expected_cash on an empty drawer.
    if (!cash || (cash.expectedCash !== undefined && !Number.isFinite(cash.expectedCash)) ||
        !cash.currency?.trim()) {
      throw new InvalidCurrentSessionError();
    }
    const figures = cashFigures(cash);
    if (activeId === sessionId && figures.currency) {
      useTillCurrencyStore.getState().setDrawerCurrency(figures.currency);
      recordAccess(true, figures.currency);
    }
    return figures;
  } catch (error) {
    // A server fault refuses nobody, so it leaves the access last proven as it was.
    if (current() && !lostDrawerConnection(error) && !isServerFault(error)) recordAccess(false);
    throw error;
  } finally {
    stop();
  }
}

function cashFigures(cash: SessionCash): SessionCashFigures {
  const currency = cash?.currency?.trim().toUpperCase();
  const movementTotals = (cash.movementTotals ?? []).flatMap((row) => {
    const { currency, kind, paymentMethod, amount } = row;
    if (!currency || !kind || kind === "void" || !paymentMethod || !amount ||
        !/^\d+(\.\d{1,3})?$/.test(amount)) return [];
    return [{ currency, kind, paymentMethod, amount }];
  });
  return {
    ...(movementTotals.length ? { movementTotals } : {}),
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
