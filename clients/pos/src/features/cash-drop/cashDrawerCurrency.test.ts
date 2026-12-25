import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  entryCurrencyFields,
  processCashDrawerAction,
  typedDecimals,
  type EntryCurrency,
} from "./cashDrawerWorkflow";
import { buildRegisterEntryRequest } from "./cashMovementQueueSync";
import { tillCurrenciesFrom } from "../../shared/stores/tillCurrencyStore";
import { useCashMovementQueueStore, type CashMovementPayload } from "../../shared/stores/cashMovementQueueStore";
import { openTradeDrawer, resetTradeDrawer } from "./tradeFixture";

beforeEach(() => {
  resetTradeDrawer();
  openTradeDrawer();
});
afterEach(resetTradeDrawer);

const lira: EntryCurrency = { code: "LBP", minorUnits: 2, rate: "89500", isBase: false, isDrawerCurrency: false };
const dinar: EntryCurrency = { code: "KWD", minorUnits: 3, rate: "0.307", isBase: false, isDrawerCurrency: false };
const dollar: EntryCurrency = { code: "USD", minorUnits: 2, rate: "1", isBase: true, isDrawerCurrency: true };

const drawer = () => ({ openDrawer: vi.fn(), cashDrop: vi.fn(), paidOut: vi.fn(), paidIn: vi.fn() });
const context = {
  branchId: 1, terminalId: 2, employeeId: 3, activeSessionId: 10,
  operatorToken: "signed.employee.token", resolveSessionId: vi.fn(async () => 10),
};

describe("entry currency", () => {
  it("sends the currency and the till's rate, but no rate for the base", () => {
    expect(entryCurrencyFields(lira)).toEqual({ currency: "LBP", exchange_rate: "89500" });
    expect(entryCurrencyFields(dinar)).toEqual({ currency: "KWD", exchange_rate: "0.307" });
    expect(entryCurrencyFields(dollar)).toEqual({ currency: "USD" });
    expect(entryCurrencyFields({ ...lira, rate: undefined })).toEqual({ currency: "LBP" });
    expect(entryCurrencyFields(null)).toEqual({});
  });

  it("counts typed decimals", () => {
    expect(typedDecimals("12")).toBe(0);
    expect(typedDecimals("12.5")).toBe(1);
    expect(typedDecimals(" 1.005 ")).toBe(3);
    // Trailing zeros change nothing the server stores.
    expect(typedDecimals("1.0050")).toBe(3);
    expect(typedDecimals("12.500")).toBe(1);
    expect(typedDecimals("10.000")).toBe(0);
  });

  it("counts the decimals of exponent notation, which a number input accepts", () => {
    expect(typedDecimals("1e-3")).toBe(3);
    expect(typedDecimals("1.5E-2")).toBe(3);
    expect(typedDecimals("1.25e1")).toBe(1);
    expect(typedDecimals("1.2345e2")).toBe(2);
    expect(typedDecimals("2e3")).toBe(0);
    // Text that is not a number never fits a currency's decimals.
    expect(typedDecimals("1.2.3")).toBe(Number.POSITIVE_INFINITY);
  });

  it("refuses more decimals than the currency takes before anything is sent or queued", async () => {
    const syncMovement = vi.fn(async () => undefined);
    const enqueueMovement = vi.fn(useCashMovementQueueStore.getState().enqueue);
    const d = drawer();
    await expect(
      processCashDrawerAction({
        action: "paid_out", amountInput: "1.005", reason: "Supplier", drawer: d, context,
        syncMovement, enqueueMovement, currency: lira,
      }),
    ).rejects.toThrow("This currency does not take that many decimals.");
    expect(syncMovement).not.toHaveBeenCalled();
    expect(enqueueMovement).not.toHaveBeenCalled();
    expect(d.paidOut).not.toHaveBeenCalled();
  });

  it("takes three decimals in Kuwaiti dinars and keeps them apart from the drawer", async () => {
    const syncMovement = vi.fn<(action: string, payload: CashMovementPayload) => Promise<void>>(async () => undefined);
    const d = drawer();
    await processCashDrawerAction({
      action: "paid_out", amountInput: "1.005", reason: "Supplier", drawer: d, context,
      syncMovement, enqueueMovement: vi.fn(useCashMovementQueueStore.getState().enqueue), currency: dinar,
    });
    const payload = syncMovement.mock.calls[0][1];
    expect(payload.amount).toBe(1.005);
    expect(payload.currency).toBe("KWD");
    expect(payload.exchange_rate).toBe("0.307");
    expect(d.paidOut).toHaveBeenCalledWith(1.005, "Supplier", "KWD", expect.objectContaining({
      clientEntryId: payload.client_entry_id, kind: "paid_out", currency: "KWD",
    }));
  });

  it("keeps the till's rate on an entry queued offline", async () => {
    const enqueueMovement = vi.fn(useCashMovementQueueStore.getState().enqueue);
    await processCashDrawerAction({
      action: "drop", amountInput: "895000", reason: "Safe", drawer: drawer(), context,
      syncMovement: vi.fn(async () => { throw new TypeError("Failed to fetch"); }),
      enqueueMovement, currency: lira,
    });
    expect(enqueueMovement).toHaveBeenCalledTimes(1);
    expect(enqueueMovement.mock.calls[0][0].payload).toMatchObject({ currency: "LBP", exchange_rate: "89500", amount: 895000 });
  });

  it("counts an entry in the drawer's own currency in the drawer", async () => {
    const d = drawer();
    await processCashDrawerAction({
      action: "paid_in", amountInput: "12.50", reason: "Float", drawer: d, context,
      syncMovement: vi.fn(async () => undefined), enqueueMovement: vi.fn(useCashMovementQueueStore.getState().enqueue), currency: dollar,
    });
    // Counted in the drawer: no currency of its own, only the slip keeps it.
    expect(d.paidIn).toHaveBeenCalledWith(12.5, "Float", undefined, expect.objectContaining({ kind: "cash_in" }));
  });

  it("puts the currency and rate on the Register request", () => {
    const request = buildRegisterEntryRequest("paid_out", {
      branch_id: 1, session_id: 10, employee_id: 3, amount: 1.005,
      client_entry_id: "entry-0001", currency: "KWD", exchange_rate: "0.307",
    });
    expect(request.currency).toBe("KWD");
    expect(request.exchangeRate).toBe("0.307");
    const plain = buildRegisterEntryRequest("drop", { branch_id: 1, session_id: 10, employee_id: 3, amount: 5, client_entry_id: "entry-0002" });
    expect(plain.currency).toBeUndefined();
    expect(plain.exchangeRate).toBeUndefined();
  });

  it("reads the business's currencies with the base first at rate 1", () => {
    const { base, currencies } = tillCurrenciesFrom({
      baseCurrency: "USD",
      rates: [
        { code: "LBP", minorUnits: 2, rate: "89500", source: "auto" },
        { code: "KWD", minorUnits: 3, source: "none" },
      ],
    });
    expect(base).toEqual({ code: "USD", minorUnits: 2, rate: "1" });
    expect(currencies).toEqual([
      { code: "USD", minorUnits: 2, rate: "1" },
      { code: "LBP", minorUnits: 2, rate: "89500" },
      { code: "KWD", minorUnits: 3 },
    ]);
  });
});
