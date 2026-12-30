import React, { useEffect, useMemo, useRef, useState } from "react";
import type { LucideIcon } from "lucide-react";
import { Banknote, BookUser, CreditCard, Gift, Smartphone } from "lucide-react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router-dom";
import { motion } from "motion/react";
import { toast } from "sonner";
import { BUSINESS_ID_HEADER, createOneKitClient } from "@voxire/api";
import { FLAG_KEYS, useFeatureFlag } from "@voxire/config";
import { OrderServiceClient } from "@voxire/voxie/pos/orders/v1/client";
import { OrderPaymentServiceClient } from "@voxire/voxie/pos/orders/payments/v1/client";
import POSLayout from "../../layouts/POSLayout";
import { useCartStore } from "../../shared/stores/cartStore";
import { useSettingsStore } from "../../shared/stores/settingsStore";
import { useBusinessName } from "../../shared/hooks/useBusinessName";
import { useOfflineQueueStore } from "../../shared/stores/offlineQueueStore";
import { useOrderTrade } from "../orders/useOrderTrade";
import { confirmOrderTotal } from "../orders/orderTotal";
import { useOrderDiscountStore } from "../../shared/stores/orderDiscountStore";
import { formatCurrency } from "../../shared/utils/format";
import { roundTotal } from "../../shared/utils/orderCalc";
import { closePaidCart, isPaidOrder, type PaidCart } from "../orders/paidCart";
import { PaidCartNotice } from "../orders/PaidCartNotice";
import { changesNotSaved, chargeFailed, showPaymentError } from "./paymentFailure";
import {
  buildCashTender,
  buildCheckoutOrder,
  buildCreateOrderPayload,
  buildOfflineTender,
  processCheckout,
  queuesOffline,
  type CheckoutPaymentMethod,
} from "./checkoutWorkflow";
import { roundCents } from "../../shared/utils/orderCalc";
import { giftScope, GiftOrderUnconfirmed, hasPendingGift, pendingGiftForMutation, priorGift, settleGift } from "./giftSettlement";
import { useGiftVerification } from "./useGiftVerification";
import { buildReceiptFromOrder, printedPaymentMethod } from "./receiptArtifact";
import { useReceiptsStore } from "../../shared/stores/receiptsStore";
import { useCashDrawerStore, type SwapSide } from "../../shared/stores/cashDrawerStore";
import type { OfflineCashLine } from "../../shared/types/pos";
import { useTillCurrencyStore } from "../../shared/stores/tillCurrencyStore";
import SaleCashPanel from "./SaleCashPanel";
import { planSaleCash, saleCashDrawerCurrency, type TenderRow } from "./saleCashWorkflow";
import { fetchSessionCash } from "../close-session/sessionCash";
import { printReceiptAndOpenDrawer, openDrawer } from "./paymentHardware";
import { resetAfterCheckout } from "./checkoutState";
import { shortOrderNumber } from "../../shared/utils/orderNumber";
import {
  isCounterTicketOrder,
  openCounterTicket,
} from "../rennili/counterTicket";
import QrPayPanel from "./QrPayPanel";
import { earnPointsAfterPayment } from "../loyalty/loyaltyWorkflow";
import {
  buildOrderCompatPayload,
  buildResumeOrderPayload,
  createOrderCompat,
  requiresCompatOrder,
  persistResumedOrder,
} from "../orders/orderCompatWorkflow";
import {
  findFailingCartItems,
  formatFailingItemNames,
  UnresolvedPriceError,
  type UnresolvedPricedItemIds,
} from "./unresolvedPriceError";

const orderClient = createOneKitClient(OrderServiceClient, "pos");
const orderPaymentClient = createOneKitClient(OrderPaymentServiceClient, "pos");

const RENNILI_PRINT_WAIT_MS = 2500;
const PAID_MESSAGE_MS = 20_000;
/** The server saves changes to an order only before the kitchen starts on it. */
const CHANGEABLE = ["held", "pending", "confirmed"];

const settleWithin = <T,>(promise: Promise<T>, ms: number): Promise<T | null> => {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const timeout = new Promise<null>((resolve) => {
    timer = setTimeout(() => resolve(null), ms);
  });
  return Promise.race([promise, timeout]).finally(() => clearTimeout(timer));
};

/** Drawer movements for sale lines: the drawer's own currency carries none. */
const drawerSides = (
  lines: OfflineCashLine[],
  drawerCurrency: string,
): SwapSide[] =>
  lines.map((line) =>
    line.currency === drawerCurrency
      ? { amount: line.amount }
      : { amount: line.amount, currency: line.currency },
  );

const fmt = (n: number): string =>
  new Intl.NumberFormat("en-US", { style: "currency", currency: "USD" }).format(
    n,
  );

const Payment: React.FC = () => {
  const { t } = useTranslation();
  const navigate = useNavigate();
  // Slice selectors keep the checkout screen from re-rendering on unrelated
  // cart writes (branchId, kitchen notes, persisted-hydration).
  const items = useCartStore((s) => s.items);
  const subtotalFn = useCartStore((s) => s.subtotal);
  const taxTotalFn = useCartStore((s) => s.taxTotal);
  const discountTotalFn = useCartStore((s) => s.discountTotal);
  const totalFn = useCartStore((s) => s.total);
  const storedTip = useCartStore((s) => s.tipAmount);
  const clearCart = useCartStore((s) => s.clearCart);
  const newOrder = useCartStore((s) => s.newOrder);
  const removeItem = useCartStore((s) => s.removeItem);
  const customerId = useCartStore((s) => s.customerId);
  const customerName = useCartStore((s) => s.customerName);
  const orderType = useCartStore((s) => s.orderType);
  const tableId = useCartStore((s) => s.tableId);
  const notes = useCartStore((s) => s.notes);
  const kitchenNotes = useCartStore((s) => s.kitchenNotes);
  const trade = useOrderTrade("checkout");
  // Stable local reference for the QR panel - regenerating it per render
  // would change the QR code under the customer's camera.
  const [localOrderRef] = useState(() => `local-${Date.now().toString(36)}`);
  const printer = useSettingsStore((s) => s.printer);
  const businessName = useBusinessName();
  const tablesEnabled = useSettingsStore((s) => s.features.tables);
  const cashDrawerEnabled = useSettingsStore((s) => s.features.cashDrawer);
  const giftCardsEnabled = useSettingsStore((s) => s.features.giftCards);
  const onAccountEnabled = useFeatureFlag(FLAG_KEYS.APP_POS_REGISTER);
  const enqueueOffline = useOfflineQueueStore((s) => s.enqueue);
  const addReceipt = useReceiptsStore((s) => s.add);
  const recordCashSale = useCashDrawerStore((s) => s.recordCashSale);
  const recordSaleCash = useCashDrawerStore((s) => s.recordSaleCash);
  const [method, setMethod] = useState<CheckoutPaymentMethod>("card");
  const [processing, setProcessing] = useState(false);
  const [paidGiftOrder, setPaidGiftOrder] = useState<number | null>(null);
  const [paidCart, setPaidCart] = useState<PaidCart | null>(null);
  const [cashAmount, setCashAmount] = useState("");
  const [cardAttested, setCardAttested] = useState(false);
  const [qrAttested, setQrAttested] = useState(false);
  const gift = useGiftVerification();
  const { code: giftCardCode, checking: verifyingGiftCard, card: verifiedGiftCard } = gift;
  const [giftCardError, setGiftCardError] = useState<string | null>(null);
  const [unresolvedPriceIds, setUnresolvedPriceIds] =
    useState<UnresolvedPricedItemIds | null>(null);
  const unresolvedCartItems = useMemo(
    () => (unresolvedPriceIds ? findFailingCartItems(items, unresolvedPriceIds) : []),
    [items, unresolvedPriceIds],
  );
  // `processing` only reaches the DOM on the next render, so a second tap in
  // the same tick still reaches handleCharge. Without this synchronous claim a
  // double-tap starts two checkouts, and two checkouts are two sales.
  const chargeInFlight = useRef(false);

  const subtotal = subtotalFn();
  const tax = taxTotalFn();
  const discount = discountTotalFn();
  // Tips are not collectible here. The payment contract carries no tip field, so
  // the only way to charge one is to inflate `amount_paid`, which the server
  // stores as `change_due` (amount_paid - total). That books tip money as
  // change, overstates cash_sales against the drawer at close, and caps refunds
  // at the tip-free order total. Do not re-enable a tip control without an
  // end-to-end contract, column and reconciliation change.
  const appliedTip = 0;
  // `total()` includes the cart's stored tip (e.g. a resumed held order);
  // subtracting it keeps the charge equal to the tip-free total the server
  // computes from the order lines.
  const grandTotal = roundTotal(Math.max(0, totalFn() - storedTip + appliedTip));
  const cashTender = buildCashTender(cashAmount, grandTotal);

  // A business that takes more than one currency takes cash in any of them,
  // at the till's rates, and gives change in the one the cashier picks.
  const tillCurrencies = useTillCurrencyStore((s) => s.currencies);
  const refreshTillCurrencies = useTillCurrencyStore((s) => s.refresh);
  const storedDrawerCurrency = useTillCurrencyStore((s) => s.drawerCurrency);
  const saleCashCurrency = saleCashDrawerCurrency(tillCurrencies, storedDrawerCurrency);
  const drawerCurrency = saleCashCurrency ?? "";
  const offersCurrencies = saleCashCurrency !== null;
  const [tenderRows, setTenderRows] = useState<TenderRow[]>([]);
  const [pickedChangeCurrency, setPickedChangeCurrency] = useState<string | null>(null);
  const shownRows = useMemo<TenderRow[]>(
    () => (tenderRows.length > 0 ? tenderRows : [{ currency: drawerCurrency, amountInput: "" }]),
    [tenderRows, drawerCurrency],
  );
  const changeCurrency = pickedChangeCurrency ?? drawerCurrency;
  const saleCashPlan = useMemo(
    () =>
      planSaleCash({
        cashPart: grandTotal,
        drawerCurrency,
        changeCurrency,
        rows: shownRows,
        currencies: tillCurrencies,
      }),
    [grandTotal, drawerCurrency, changeCurrency, shownRows, tillCurrencies],
  );
  const multiCurrencyCash = method === "cash" && offersCurrencies;
  const saleCashCanCharge = saleCashPlan.covered && saleCashPlan.problem === null;
  // Lines go with the sale only when some of the cash, or the change, is in
  // another currency than the drawer's; otherwise it is paid as before.
  const saleCash =
    multiCurrencyCash && saleCashCanCharge && saleCashPlan.otherCurrency
      ? {
          tendered: saleCashPlan.tendered,
          change: saleCashPlan.change,
          ...(saleCashPlan.orderExchangeRate
            ? { orderExchangeRate: saleCashPlan.orderExchangeRate }
            : {}),
        }
      : undefined;

  useEffect(() => {
    // Offline the last currencies and rates stay, so the sale keeps the rate
    // the till had.
    refreshTillCurrencies().catch(() => undefined);
    // Reading the open session's cash remembers the drawer's own currency,
    // so the sale is planned in it rather than in the business base.
    fetchSessionCash().catch(() => undefined);
  }, [refreshTillCurrencies]);
  const serverOrderId = useCartStore((s) => s.serverOrderId);
  const cartOrderNumber = useCartStore((s) => s.orderNumber);
  const discountSending = useOrderDiscountStore((s) => s.sending);
  const alreadyPaid = paidGiftOrder !== null && paidGiftOrder === serverOrderId;

  // There is no card terminal or payment provider wired into this app, so
  // "card" and "qr" are recorded on the operator's word alone. An attestation
  // is bound to one method at one amount: changing either voids it, so a stale
  // confirmation can never carry over to a different sale.
  useEffect(() => {
    setCardAttested(false);
    setQrAttested(false);
  }, [method, grandTotal]);

  const attested =
    method === "card" ? cardAttested : method === "qr" ? qrAttested : false;
  const recoveringGift = method === "gift_card" && hasPendingGift(serverOrderId);
  const giftCardSatisfied =
    method === "gift_card" &&
    verifiedGiftCard != null &&
    (recoveringGift || (verifiedGiftCard.active && verifiedGiftCard.balance + 0.001 >= grandTotal));
  // An order on account is owed by its customer, so it needs one.
  const hasCustomer = Boolean(customerId);
  // A fully discounted order owes nothing, so there is nothing to put on account.
  const owesSomething = grandTotal > 0;
  const tenderSatisfied =
    method === "cash"
      ? multiCurrencyCash
        ? saleCashCanCharge
        : cashTender.canCharge
      : method === "gift_card"
        ? giftCardSatisfied
        : method === "on_account"
          ? hasCustomer && owesSomething
          : attested;

  const handleVerifyGiftCard = async (): Promise<void> => {
    setGiftCardError(null);
    try {
      const verified = await gift.verify();
      if (verified === undefined) return;
      if (!verified) {
        setGiftCardError(t("payment.giftCard.notFoundSentence"));
        return;
      }
      const { active, balance } = verified;
      if (recoveringGift) return;
      if (!active) {
        setGiftCardError(t("payment.giftCard.inactiveSentence"));
      } else if (balance + 0.001 < grandTotal) {
        setGiftCardError(
          t("payment.giftCard.insufficient", {
            balance: fmt(balance),
            total: fmt(grandTotal),
          }),
        );
      }
    } catch {
      setGiftCardError(t("payment.giftCard.verifyFailed"));
    }
  };

  const handleCharge = async (): Promise<void> => {
    // The disabled button is only one way in; never let an unattested card/QR
    // tender reach the API, which would mark the order paid with no evidence
    // that money moved.
    if (!tenderSatisfied || (method === "gift_card" && !gift.isCurrent())) {
      toast.error(
        method === "cash"
          ? t("payment.checkout.cashRequired")
          : method === "gift_card"
            ? t("payment.checkout.giftCardRequired")
            : method === "on_account"
              ? hasCustomer
                ? t("payment.onAccount.nothingOwed")
                : t("payment.onAccount.needsCustomer")
              : t("payment.checkout.confirmRequired"),
      );
      return;
    }
    if (chargeInFlight.current || alreadyPaid || discountSending) return;
    chargeInFlight.current = true;
    setProcessing(true);
    setUnresolvedPriceIds(null);
    let confirmedGift: number | null = null;
    let paidOrder: number | null = null;
    // Once a sale is stored on this till, its cash, its receipt and the empty
    // cart belong to it: no later check may leave one of them out.
    let stored = false;
    let orderNumber = cartOrderNumber;
    try {
      const order = buildCheckoutOrder({
        id: localOrderRef,
        items,
        subtotal,
        tax,
        discount,
        total: grandTotal,
        tip: appliedTip,
        customerId,
        createdAt: new Date().toISOString(),
      });

      const verifiedScope = method === "gift_card" ? giftScope(verifiedGiftCard?.scope) : undefined;
      const completed = await trade.run(async ({
        sessionId, locationId, businessId, settle, write, detail, saved: readSaved, rememberOrder, check, paymentTaken,
      }) => {
        const checkUnlessStored = () => { if (!stored) check(); };
        if (verifiedScope) giftScope(verifiedScope);
        const prior = verifiedScope && serverOrderId
          ? await priorGift(String(serverOrderId), verifiedScope, sessionId, locationId, recoveringGift,
              () => write(options => orderClient.getOrderDetail({ orderId: String(serverOrderId) }, options)).then(res => res.order))
          : undefined;
        if (prior?.replay && verifiedScope) {
          await settleGift(
            String(serverOrderId),
            [{ method: "gift_card", amount: roundCents(order.total), reference: verifiedGiftCard?.code }],
            { scope: verifiedScope, items, drawer: prior.replay, replayOnly: true },
            async post => {
              check();
              if (!gift.isCurrent()) throw new GiftOrderUnconfirmed();
              await post();
              paymentTaken();
            },
          ).catch((error: unknown) => { throw chargeFailed(error); });
          return null;
        }
        const read = serverOrderId ? await readSaved(serverOrderId, prior?.order) : undefined;
        // Read before anything is saved or charged: the answer to an earlier
        // charge may have been lost. An open gift card payment is resumed instead.
        if (serverOrderId && read && isPaidOrder(read) && !pendingGiftForMutation(serverOrderId)) {
          return { paid: closePaidCart(read, check) };
        }
        const saved = serverOrderId ? await detail(serverOrderId, read) : undefined;
        const input = {
          items, locationId, tableId: tablesEnabled ? tableId : null,
          orderType, customerId, customerName, notes, kitchenNotes,
        };
        const headers = { [BUSINESS_ID_HEADER]: businessId };
        const checkout = await processCheckout({
          order,
          payload: buildCreateOrderPayload({ ...input, method, sessionId: serverOrderId ? null : sessionId }),
          method,
          existingOrderId: serverOrderId,
          persistExistingOrder: serverOrderId
            ? () => write(options => persistResumedOrder(buildResumeOrderPayload({
                ...input, orderId: serverOrderId, locationId: Number(saved?.locationId ?? 0),
              }), options)).then(async () => confirmOrderTotal(await detail(serverOrderId)))
            : undefined,
          createOrder: async generatedPayload => {
            const created = await write(options => requiresCompatOrder(items)
              ? createOrderCompat(buildOrderCompatPayload({ ...input, sessionId, paymentMethod: generatedPayload.paymentMethod }), options)
              : orderClient.createOrder(generatedPayload, options));
            orderNumber = created.orderNumber || null;
            return created;
          },
          giftCartItems: items,
          giftDrawer: verifiedScope ? {
            sessionId,
            orderSessionId: saved ? (saved.sessionId ?? "0") : String(sessionId),
            expectedProof: prior?.proof ?? null,
          } : undefined,
          giftCardCode: verifiedGiftCard?.code,
          verifiedScope,
          settle: (post, kind) => settle(async () => {
            if (verifiedScope && !gift.isCurrent()) throw new GiftOrderUnconfirmed();
            const id = useCartStore.getState().serverOrderId;
            await post();
            if (kind === "offline") stored = true;
            else paidOrder = id;
            if (verifiedScope) confirmedGift = id;
          }, kind),
          chargeOrder: async ({ idempotencyKey, ...chargePayload }) => {
            await orderPaymentClient.processPayment(chargePayload, {
              headers: { ...headers, "Idempotency-Key": idempotencyKey },
            });
          },
          queueable: !requiresCompatOrder(items),
          enqueueOffline: offlinePayload => {
            enqueueOffline(offlinePayload, {
              businessId, sessionId, locationId, tender: buildOfflineTender(method, order, saleCash),
            });
          },
          recordCashSale: (amount, id) => { checkUnlessStored(); recordCashSale(amount, id); },
          saleCash,
          recordSaleCash: saleCash
            ? () => {
                checkUnlessStored();
                recordSaleCash(
                  order.id,
                  drawerSides(saleCash.tendered, drawerCurrency),
                  drawerSides(saleCash.change, drawerCurrency),
                );
              }
            : undefined,
          onOrderCreated: rememberOrder,
        });
        if (verifiedScope && checkout.status === "online") setPaidGiftOrder(checkout.orderId);
        checkUnlessStored();
        const posOrderNumber = checkout.status === "online" ? (checkout.orderNumber ?? cartOrderNumber ?? undefined) : undefined;
        const counterTicketOrderId = checkout.status === "online" &&
          isCounterTicketOrder(orderType, tablesEnabled ? tableId : null) ? String(checkout.orderId) : undefined;
        const receipt = buildReceiptFromOrder({
          order: { ...order, number: posOrderNumber, notes }, method, printedAt: new Date().toISOString(),
        });
        // Receipt History uses the server order ID for detail and email requests.
        addReceipt(checkout.status === "online"
          ? { ...receipt, id: String(checkout.orderId), orderId: posOrderNumber || String(checkout.orderId), counterTicketOrderId }
          : receipt);
        checkUnlessStored();
        resetAfterCheckout({ newOrder, clearCart });
        return { paid: null, result: checkout, receipt, counterTicketOrderId, posOrderNumber, current: trade.unchangedCart() };
      }, !serverOrderId && queuesOffline(method));

      if (!completed) {
        if (trade.current()) {
          setPaidGiftOrder(serverOrderId);
          gift.edit("");
          toast.success(t("payment.multi.paymentComplete"));
        } else if (serverOrderId && trade.left()) {
          tellPaid(cartOrderNumber || String(serverOrderId), false);
        }
        return;
      }
      if (completed.paid) {
        setPaidCart(completed.paid);
        if (completed.paid.closed) {
          toast.success(t("payment.alreadyPaid.closed", { number: completed.paid.number }));
        }
        return;
      }
      const { result, receipt, counterTicketOrderId, posOrderNumber, current } = completed;
      // Someone else took over the till meanwhile: nothing more is sent for them.
      if (!trade.current() && !trade.left()) return;
      // Earn loyalty points for attached customer (fire-and-forget, non-blocking)
      if (result.status === "online") {
        void earnPointsAfterPayment({
          customerId,
          orderId: result.orderId,
          totalAmount: grandTotal,
        })
          .then((earn) => {
            if (current() && earn && earn.earned > 0) {
              toast.success(
                t("payment.checkout.loyaltyEarned", { count: earn.earned }),
              );
            }
          })
          .catch(() => {
            // Points are non-critical; never surface an unhandled rejection
            // after a successful checkout.
          });
      }
      if (!current()) {
        if (result.status === "online" && trade.left()) {
          tellPaid(posOrderNumber ?? String(result.orderId), true);
        }
        return;
      }
      const isCash = method === "cash";
      const renniliUrl = counterTicketOrderId ? openCounterTicket(counterTicketOrderId) : Promise.resolve(null);
      if (result.status === "queued") {
        toast.warning(t("payment.checkout.savedOffline"));
      }

      // Print receipt + open drawer via configured hardware
      const fullOrderNumber = posOrderNumber ?? order.id;
      const ticketUrl = await settleWithin(renniliUrl, RENNILI_PRINT_WAIT_MS);
      if (!current()) return;
      const hwResult = await printReceiptAndOpenDrawer({
        printer,
        items,
        subtotal,
        taxAmount: tax,
        discountAmount: discount,
        tipAmount: appliedTip,
        total: grandTotal,
        paymentMethod: printedPaymentMethod(method),
        // A sale paid in another currency prints its total; the receipt does
        // not yet show each currency handed over.
        amountPaid: !isCash
          ? grandTotal
          : multiCurrencyCash
            ? saleCash
              ? grandTotal
              : grandTotal + saleCashPlan.changeAmount
            : cashTender.received || grandTotal,
        changeDue: !isCash
          ? 0
          : multiCurrencyCash
            ? saleCash
              ? 0
              : saleCashPlan.changeAmount
            : (cashTender.change ?? 0),
        orderNumber: shortOrderNumber(fullOrderNumber),
        fullOrderNumber,
        orderNote: receipt.note,
        deliveryAddress: receipt.deliveryAddress,
        businessName: businessName ?? 'Receipt',
        // Never hold the receipt for long: a slow ticket prints without the QR.
        renniliUrl: ticketUrl ?? undefined,
        kickDrawer: isCash && cashDrawerEnabled && printer.cashDrawerKick,
      });

      if (!current()) return;
      if (hwResult.kind === "print_failed") {
        toast.warning(
          t("payment.checkout.receiptNotPrinted", { error: hwResult.error }),
        );
        // Still open drawer if printing failed but drawer was requested
        if (isCash && cashDrawerEnabled && printer.cashDrawerKick) {
          const dr = await openDrawer(printer);
          if (current() && dr.kind === "drawer_failed") {
            toast.warning(
              t("payment.checkout.drawerFailed", { error: dr.error }),
            );
          }
        }
      } else if (hwResult.kind === "drawer_failed") {
        toast.warning(
          t("payment.checkout.drawerFailed", { error: hwResult.error }),
        );
      }

      if (current()) navigate("/receipt");
    } catch (error) {
      // The money was taken, but the cart is no longer the one that was paid.
      if (paidOrder !== null && (trade.left() || (trade.current() && confirmedGift === null))) {
        tellPaid(orderNumber || String(paidOrder), false);
        return;
      }
      if (!trade.current()) return;
      if (confirmedGift !== null) {
        setPaidGiftOrder(confirmedGift);
        gift.edit("");
        toast.success(t("payment.multi.paymentComplete"));
        return;
      }
      if (error instanceof GiftOrderUnconfirmed) {
        toast.error(t("payment.multi.reopenHint"));
      } else if (error instanceof UnresolvedPriceError) {
        setUnresolvedPriceIds(error.ids);
        const failing = findFailingCartItems(items, error.ids);
        const names = formatFailingItemNames(failing);
        toast.error(
          names
            ? t("payment.unresolved.toastWithNames", { names })
            : t("payment.unresolved.toast"),
        );
      } else {
        showPaymentError(error, t, { orderId: useCartStore.getState().serverOrderId, methods: [method] });
      }
    } finally {
      setProcessing(false);
      chargeInFlight.current = false;
    }
  };

  /** Multi payment charges the order as it is saved, so the cart is saved first. */
  const openMultiPay = async (): Promise<void> => {
    if (!serverOrderId || chargeInFlight.current || discountSending) return;
    chargeInFlight.current = true;
    setProcessing(true);
    try {
      const paid = await trade.run(async ({ detail, saved: readSaved, write, check }) => {
        const saved = await readSaved(serverOrderId);
        if (hasPendingGift(serverOrderId)) return null;
        if (isPaidOrder(saved)) return closePaidCart(saved, check);
        if (!CHANGEABLE.includes(saved.status ?? "")) {
          confirmOrderTotal(saved);
          return null;
        }
        await write(options => persistResumedOrder(buildResumeOrderPayload({
          orderId: serverOrderId, items, locationId: Number(saved.locationId ?? 0),
          tableId: tablesEnabled ? tableId : null,
          orderType, customerId, customerName, notes, kitchenNotes,
        }), options)).catch((error: unknown) => { throw changesNotSaved(error); });
        confirmOrderTotal(await detail(serverOrderId));
        return null;
      });
      if (paid) {
        setPaidCart(paid);
        if (paid.closed) toast.success(t("payment.alreadyPaid.closed", { number: paid.number }));
        return;
      }
      if (trade.current()) navigate(`/payment/${serverOrderId}`);
    } catch (error) {
      if (trade.current()) showPaymentError(error, t, { orderId: serverOrderId });
    } finally {
      setProcessing(false);
      chargeInFlight.current = false;
    }
  };

  /** For a payment that went through without this screen: nothing was printed or opened. */
  const tellPaid = (number: string, hasReceipt: boolean): void => {
    const change = multiCurrencyCash
      ? { due: saleCashPlan.changeAmount, amount: formatCurrency(saleCashPlan.changeAmount, saleCashPlan.changeCurrency) }
      : { due: cashTender.change ?? 0, amount: formatCurrency(cashTender.change ?? 0, storedDrawerCurrency ?? undefined) };
    const details = [
      ...(method === "cash" && change.due > 0 ? [t("payment.alreadyPaid.change", { amount: change.amount })] : []),
      ...(method === "cash" ? [t("payment.alreadyPaid.drawer")] : []),
      ...(hasReceipt ? [t("payment.alreadyPaid.receipt")] : []),
    ];
    toast.success(t("payment.alreadyPaid.paid", { number }), {
      description: details.join(" ") || undefined,
      // Long enough to count the change by.
      duration: PAID_MESSAGE_MS,
    });
  };

  const handleRemoveUnresolvedItems = (): void => {
    if (unresolvedCartItems.length === 0) return;
    const removedNames = formatFailingItemNames(unresolvedCartItems);
    for (const item of unresolvedCartItems) {
      removeItem(item.lineId);
    }
    setUnresolvedPriceIds(null);
    toast.success(
      removedNames
        ? t("payment.unresolved.removedNames", { names: removedNames })
        : t("payment.unresolved.removedGeneric"),
    );
  };

  useEffect(() => {
    if (items.length === 0 && !(paidGiftOrder && chargeInFlight.current)) {
      navigate("/", { replace: true });
    }
  }, [items.length, navigate, paidGiftOrder]);

  if (items.length === 0) return null;

  const methods: {
    id: CheckoutPaymentMethod;
    label: string;
    icon: LucideIcon;
  }[] = [
    { id: "card", label: t("payment.method.card"), icon: CreditCard },
    { id: "cash", label: t("payment.method.cash"), icon: Banknote },
    { id: "qr", label: t("payment.method.qr"), icon: Smartphone },
    ...(giftCardsEnabled
      ? [{ id: "gift_card" as const, label: t("payment.method.giftCard"), icon: Gift }]
      : []),
    ...(onAccountEnabled
      ? [{ id: "on_account" as const, label: t("payment.method.onAccount"), icon: BookUser }]
      : []),
  ];
  // Four or five methods sit two by two once on account is offered; without
  // it the row keeps the layout tills already know.
  const methodsInGrid = methods.some((m) => m.id === "on_account");

  return (
    <POSLayout>
      <div className="h-full flex items-center justify-center p-6">
        <div className="w-full max-w-md bg-pos-card border border-pos-border rounded-2xl p-6 space-y-5">
          <button
            className="text-sm text-pos-muted hover:text-pos-text transition-colors"
            onClick={() => navigate("/")}
          >
            <span aria-hidden="true" className="pos-directional-icon inline-block">←</span> {t("payment.checkout.backToPos")}
          </button>
          <div className="flex items-center justify-between">
            <h1 className="text-xl font-bold text-pos-text">
              {t("payment.title")}
            </h1>
            <div className="flex gap-2">
              <button
                className="text-xs text-pos-muted hover:text-pos-text border border-pos-border rounded-lg px-3 py-1.5 transition-colors"
                onClick={() =>
                  navigate(
                    serverOrderId
                      ? `/split-bill/${serverOrderId}`
                      : "/split-bill/current",
                  )
                }
              >
                {t("payment.splitPayment")}
              </button>
              {serverOrderId && (
                <button
                  className="text-xs text-pos-muted hover:text-pos-text border border-pos-border rounded-lg px-3 py-1.5 transition-colors"
                  disabled={processing || discountSending}
                  onClick={() => void openMultiPay()}
                >
                  {t("payment.checkout.multiPay")}
                </button>
              )}
            </div>
          </div>

          <PaidCartNotice paid={paidCart} />

          {/* Summary */}
          {unresolvedCartItems.length > 0 && (
            <div
              role="alert"
              className="rounded-xl border border-amber-500/40 bg-amber-500/10 p-3.5 space-y-2.5"
            >
              <p className="text-sm font-semibold text-amber-200">
                {t("payment.unresolved.title")}
              </p>
              <p className="text-xs text-pos-muted">
                {unresolvedCartItems.length === 1
                  ? t("payment.unresolved.bodyOne")
                  : t("payment.unresolved.bodyMany")}
              </p>
              <ul className="list-disc ps-5 text-xs text-pos-text space-y-0.5">
                {unresolvedCartItems.map((item) => (
                  <li key={item.lineId}>
                    {item.quantity}× {item.name}
                  </li>
                ))}
              </ul>
              <button
                type="button"
                onClick={handleRemoveUnresolvedItems}
                className="w-full py-2 px-3 rounded-lg bg-amber-400 text-black font-semibold text-xs hover:bg-amber-300 transition-colors"
              >
                {unresolvedCartItems.length === 1
                  ? t("payment.unresolved.removeOne")
                  : t("payment.unresolved.removeMany", {
                      n: unresolvedCartItems.length,
                    })}
              </button>
            </div>
          )}
          <div className="space-y-2 text-sm">
            {items.map((item) => (
              <div
                key={item.id}
                className="flex justify-between text-pos-muted"
              >
                <span>
                  {item.quantity}× {item.name}
                </span>
                <span>{fmt(item.price * item.quantity)}</span>
              </div>
            ))}
            <div className="h-px bg-pos-border my-2" />
            <div className="flex justify-between text-pos-muted">
              <span>{t("payment.summary.subtotal")}</span>
              <span>{fmt(subtotal)}</span>
            </div>
            {discount > 0 && (
              <div className="flex justify-between text-pos-muted">
                <span>{t("payment.summary.discount")}</span>
                <span>-{fmt(discount)}</span>
              </div>
            )}
            <div className="flex justify-between text-pos-muted">
              <span>{t("payment.summary.tax")}</span>
              <span>{fmt(tax)}</span>
            </div>
            {appliedTip > 0 && (
              <div className="flex justify-between text-pos-muted">
                <span>{t("payment.summary.tip")}</span>
                <span>{fmt(appliedTip)}</span>
              </div>
            )}
            <div className="flex justify-between font-bold text-pos-text text-base pt-1">
              <span>{t("payment.summary.total")}</span>
              <span>{fmt(grandTotal)}</span>
            </div>
          </div>

          {/* Method selector */}
          <div className={methodsInGrid ? "grid grid-cols-2 gap-2" : "flex flex-wrap gap-2"}>
            {methods.map((m) => {
              const Icon = m.icon;
              return (
                <button
                  key={m.id}
                  className={`flex-1 ${methodsInGrid ? "" : "min-w-[5.5rem] "}min-h-11 inline-flex items-center justify-center gap-2 py-2.5 rounded-xl text-sm font-medium border transition-colors ${
                    method === m.id
                      ? "bg-pos-text text-pos-bg border-transparent"
                      : "border-pos-border text-pos-muted hover:border-white/20"
                  }`}
                  onClick={() => setMethod(m.id)}
                  aria-pressed={method === m.id}
                >
                  <Icon className="h-4 w-4" aria-hidden="true" />
                  {m.label}
                </button>
              );
            })}
          </div>

          {method === "card" && (
            <div className="space-y-2">
              <p className="text-sm text-pos-muted text-center">
                {t("payment.checkout.cardNoTerminal")}
              </p>
              <button
                type="button"
                onClick={() => setCardAttested((v) => !v)}
                aria-pressed={cardAttested}
                className={`w-full rounded-xl border px-4 py-3 text-start text-sm font-medium transition-colors ${
                  cardAttested
                    ? "border-pos-text bg-pos-text text-pos-bg"
                    : "border-pos-border text-pos-muted hover:border-white/20"
                }`}
              >
                {cardAttested
                  ? t("payment.checkout.cardAttested", { amount: fmt(grandTotal) })
                  : t("payment.checkout.cardTapToAttest")}
              </button>
              <p className="text-xs text-pos-muted text-center">
                {t("payment.checkout.cardRecordsAttested")}
              </p>
            </div>
          )}

          {multiCurrencyCash && (
            <SaleCashPanel
              cashPart={grandTotal}
              drawerCurrency={drawerCurrency}
              currencies={tillCurrencies}
              rows={shownRows}
              onRowsChange={setTenderRows}
              changeCurrency={changeCurrency}
              onChangeCurrency={setPickedChangeCurrency}
              plan={saleCashPlan}
            />
          )}

          {method === "cash" && !multiCurrencyCash && (
            <div className="space-y-2">
              <label className="text-xs font-semibold uppercase tracking-wide text-pos-muted">
                {t("payment.checkout.amountReceived")}
              </label>
              <input
                className="w-full bg-pos-input border border-pos-border rounded-xl px-4 py-3 text-pos-text text-sm outline-none focus:border-white/20 transition-colors"
                type="number"
                step="0.01"
                min={grandTotal}
                value={cashAmount}
                onChange={(e) => setCashAmount(e.target.value)}
                placeholder={fmt(grandTotal)}
              />
              {cashTender.change !== null && cashTender.change >= 0 && (
                <motion.div
                  className="text-center text-sm text-success font-medium"
                  initial={{ opacity: 0 }}
                  animate={{ opacity: 1 }}
                >
                  {t("payment.checkout.change", {
                    amount: fmt(cashTender.change),
                  })}
                </motion.div>
              )}
            </div>
          )}

          {method === "qr" && (
            <QrPayPanel
              orderId={localOrderRef}
              amount={grandTotal}
              onAttested={() => setQrAttested(true)}
              onReset={() => setQrAttested(false)}
            />
          )}

          {method === "gift_card" && (
            <div className="space-y-2.5">
              <label
                htmlFor="checkout-gift-card-code"
                className="text-xs font-semibold uppercase tracking-wide text-pos-muted"
              >
                {t("payment.giftCard.codeLabel")}
              </label>
              <div className="flex gap-2">
                <input
                  id="checkout-gift-card-code"
                  value={giftCardCode}
                  disabled={processing}
                  onChange={(e) => {
                    gift.edit(e.target.value);
                    setGiftCardError(null);
                  }}
                  placeholder="GC-XXXX-XXXX"
                  className="flex-1 bg-pos-input border border-pos-border rounded-xl px-4 py-3 text-pos-text font-mono text-sm outline-none focus:border-white/20 transition-colors"
                />
                <button
                  type="button"
                  onClick={() => void handleVerifyGiftCard()}
                  disabled={processing || verifyingGiftCard || !giftCardCode.trim()}
                  className="px-4 rounded-xl bg-white/10 hover:bg-white/20 text-pos-text text-xs font-semibold disabled:opacity-50"
                >
                  {verifyingGiftCard
                    ? t("payment.giftCard.checking")
                    : t("payment.giftCard.verify")}
                </button>
              </div>
              {verifiedGiftCard && verifiedGiftCard.active && verifiedGiftCard.balance + 0.001 >= grandTotal && (
                <p className="text-xs font-semibold text-emerald-300">
                  {t("payment.giftCard.verified", {
                    code: verifiedGiftCard.code,
                    balance: fmt(verifiedGiftCard.balance),
                    after: fmt(Math.max(0, verifiedGiftCard.balance - grandTotal)),
                  })}
                </p>
              )}
              {giftCardError && <p className="text-xs text-destructive">{giftCardError}</p>}
            </div>
          )}

          {method === "on_account" && (
            <div className="space-y-2" aria-live="polite">
              {hasCustomer && !owesSomething ? (
                <p role="alert" className="text-sm text-amber-200 text-center">
                  {t("payment.onAccount.nothingOwed")}
                </p>
              ) : hasCustomer ? (
                <p className="text-sm text-pos-text text-center">
                  {t("payment.onAccount.owes", {
                    name: customerName || t("payment.onAccount.thisCustomer"),
                    amount: fmt(grandTotal),
                  })}
                </p>
              ) : (
                <p role="alert" className="text-sm text-amber-200 text-center">
                  {t("payment.onAccount.needsCustomer")}
                </p>
              )}
              <p className="text-xs text-pos-muted text-center">
                {t("payment.onAccount.noDrawer")}
              </p>
            </div>
          )}

          <button
            className="w-full py-3.5 rounded-xl bg-pos-text text-pos-bg font-bold text-sm hover:opacity-90 disabled:opacity-40 transition-opacity"
            onClick={handleCharge}
            disabled={processing || alreadyPaid || discountSending || !tenderSatisfied}
          >
            {processing ? (
              <span className="inline-flex items-center gap-2">
                <span className="w-4 h-4 border-2 border-pos-bg border-t-transparent rounded-full animate-spin-slow" />
                {t("payment.processing")}
              </span>
            ) : method === "on_account" ? (
              t("payment.onAccount.confirm", { amount: fmt(grandTotal) })
            ) : (
              t("payment.checkout.confirmPayment", { amount: fmt(grandTotal) })
            )}
          </button>
          {(method === "card" || method === "qr") && (
            <p className="text-xs text-pos-muted text-center">
              {t("payment.checkout.operatorAttested")}
            </p>
          )}
        </div>
      </div>
    </POSLayout>
  );
};

export default Payment;
