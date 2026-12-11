import { createOneKitClient } from "@voxire/api";
import { SessionServiceClient } from "@voxire/voxie/pos/session/v1/client";
import { resolveOpenSessionId } from "./closeSessionWorkflow";

const sessionClient = createOneKitClient(SessionServiceClient, "pos");

/**
 * The cash this register's open session handled, as the server counts it.
 * Close Session and Day Summary both show `expectedCash` from here, so they
 * always agree, and neither counts another register's sales.
 */
export interface SessionCashFigures {
  openingFloat: number;
  cashSales: number;
  cashRefunds: number;
  drops: number;
  paidIns: number;
  paidOuts: number;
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
  const res = await sessionClient.getSessionCash({ id: String(sessionId) });
  const cash = res.cash;
  return {
    openingFloat: amount(cash?.openingFloat),
    cashSales: amount(cash?.cashSales),
    cashRefunds: amount(cash?.cashRefunds),
    drops: amount(cash?.drops),
    paidIns: amount(cash?.paidIns),
    paidOuts: amount(cash?.paidOuts),
    expectedCash: amount(cash?.expectedCash),
  };
}
