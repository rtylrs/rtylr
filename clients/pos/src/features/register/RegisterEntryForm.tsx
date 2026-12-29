import { closeIdentity } from '../close-session/closeIdentity';
import { useCloseIdentity } from '../close-session/useCloseIdentity';
import React, { useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import { slipToastId } from './slip/printSlip';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { useCashMovementQueueStore } from '../../shared/stores/cashMovementQueueStore';
import { useExpenseCategoryStore } from '../../shared/stores/expenseCategoryStore';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { useTerminalContextStore } from '../../shared/stores/terminalContextStore';
import type { TillCurrency } from '../../shared/stores/tillCurrencyStore';
import { formatCurrency } from '../../shared/utils/format';
import { errorText } from '../../shared/utils/translatableError';
import ReasonPicker from '../../shared/components/ReasonPicker';
import {
  MAX_NOTE_LENGTH,
  NO_CHOICE,
  choiceReady,
  type ReasonChoice,
} from '../../shared/services/reasons/reasonChoice';
import { NoOpenRegisterSessionError, resolveOpenSessionId } from '../close-session/closeSessionWorkflow';
import {
  processCashDrawerAction,
  type EntryCurrency,
  type EntrySupplier,
} from '../cash-drop/cashDrawerWorkflow';
import { syncCashMovementWithApi } from '../cash-drop/cashMovementQueueSync';
import { resolveTenantBusinessId } from '@voxire/api';
import type { CashRegisterType, CashTypeId } from './registerTypes';
import ReceiptFields, { EMPTY_RECEIPT, type ReceiptValue } from './receipt/ReceiptFields';
import { forgetReceiptPhoto, keepReceiptPhoto } from './receipt/receiptPhotoQueue';
import SupplierPicker from './supplier/SupplierPicker';
import WhatArrived from './goods/WhatArrived';
import { NO_GOODS, entryGoods, goodsProblem, type ArrivedGoods } from './goods/arrivedGoods';
import { TranslatableError } from '../../shared/utils/translatableError';

interface RegisterEntryFormProps {
  type: CashRegisterType & { action: NonNullable<CashRegisterType['action']> };
  /** The base first, then every other currency the business takes. */
  currencies: TillCurrency[];
  /** The drawer's own currency, the one its expected cash is counted in. */
  drawerCurrency: string | null;
  /** Whether the server is known to keep a note apart from the reason. */
  takesNotes: boolean;
  /**
   * Opens the slip of the entry just recorded, or gives null when it has none.
   * When given, the message that confirms the entry offers "Print slip".
   */
  slipFor?: (clientEntryId: string) => (() => void) | null;
}

/** Long enough to reach for the button after the message appears. */
const SLIP_TOAST_MS = 10_000;

const RECORDED_KEY: Record<CashTypeId, string> = {
  supplier_payment: 'register.recorded.supplierPayment',
  expense: 'register.recorded.expense',
  paid_out: 'register.recorded.paidOut',
  cash_in: 'register.recorded.cashIn',
  drop: 'register.recorded.drop',
  top_up: 'register.recorded.topUp',
  swap: 'register.recorded.swap',
  float: 'register.recorded.float',
};

const inputClass =
  'w-full h-12 px-3 rounded-lg bg-white/8 border border-pos-border text-pos-text text-base outline-none focus:border-pos-text';

const RegisterEntryForm: React.FC<RegisterEntryFormProps> = ({
  type,
  currencies,
  drawerCurrency,
  takesNotes,
  slipFor,
}) => {
  const { t, i18n } = useTranslation();
  const locale = i18n.resolvedLanguage || i18n.language;
  const openDrawer = useCashDrawerStore((s) => s.openDrawer);
  const cashDrop = useCashDrawerStore((s) => s.cashDrop);
  const paidOut = useCashDrawerStore((s) => s.paidOut);
  const paidIn = useCashDrawerStore((s) => s.paidIn);
  const origin = useCloseIdentity();
  const sending = useRef(false);
  const enqueueMovement = useCashMovementQueueStore((s) => s.enqueue);
  const branchId = useTerminalContextStore((s) => s.locationId);
  const terminalId = useTerminalContextStore((s) => s.terminalId);
  const employee = useEmployeeSessionStore((s) => s.employee);
  const activeSessionId = useRegisterSessionStore((s) => s.activeSession?.id ?? null);
  const [amount, setAmount] = useState('');
  // A type that says why by itself, as a drop to the safe does, takes only the note.
  const [choice, setChoice] = useState<ReasonChoice>(NO_CHOICE);
  const categories = useExpenseCategoryStore((s) => s.categories);
  const [categoryId, setCategoryId] = useState('');
  const [pickedCurrency, setPickedCurrency] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const [receipt, setReceipt] = useState<ReceiptValue>(EMPTY_RECEIPT);
  const [supplier, setSupplier] = useState<EntrySupplier | null>(null);
  const [goods, setGoods] = useState<ArrivedGoods>(NO_GOODS);

  const changeSupplier = (next: EntrySupplier | null) => {
    setSupplier(next);
    // An order belongs to the supplier it was picked for; lines typed by hand stay.
    if (goods.order && next?.id !== supplier?.id) {
      setGoods({ order: null, lines: goods.lines.filter((line) => !line.orderLineId) });
    }
  };

  // The opening float is the drawer's own count, always in its own currency.
  const offersCurrencies = currencies.length > 1 && type.id !== 'float';
  const baseCode = currencies[0]?.code ?? '';
  const entryCurrency = useMemo<EntryCurrency | null>(() => {
    if (!offersCurrencies) return null;
    const fallback = currencies.find((c) => c.code === drawerCurrency) ?? currencies[0];
    const picked = currencies.find((c) => c.code === pickedCurrency) ?? fallback;
    return {
      code: picked.code,
      minorUnits: picked.minorUnits,
      rate: picked.rate,
      isBase: picked.code === baseCode,
      isDrawerCurrency: picked.code === drawerCurrency,
    };
  }, [offersCurrencies, currencies, pickedCurrency, drawerCurrency, baseCode]);

  const amountId = `register-amount-${type.id}`;
  const categoryFieldId = `register-category-${type.id}`;
  const noteId = `register-note-${type.id}`;
  const missingReason = type.needsReason && !choiceReady(choice);

  const submit = async (event: React.FormEvent) => {
    event.preventDefault();
    if (sending.current || submitting || missingReason) return;
    if (type.supplier && !supplier) {
      toast.error(t('register.errors.supplierRequired'));
      return;
    }
    const goodsError = type.supplier ? goodsProblem(goods, locale) : null;
    if (goodsError) {
      toast.error(t(goodsError));
      return;
    }
    // Whoever reviews an expense must be able to tell what it was. A
    // supplier payment is told by its supplier.
    if (type.category && !type.supplier && !categoryId && !receipt.description.trim()) {
      toast.error(
        t(categories.length > 0 ? 'register.errors.categoryOrDescription' : 'register.errors.descriptionRequired'),
      );
      return;
    }
    const categoryName = categories.find((category) => category.id === categoryId)?.name;
    sending.current = true;
    setSubmitting(true);
    // The photo is kept under the entry's own id before the entry is sent, so
    // it can be attached once the server has the entry, now or after a sync.
    const clientEntryId = crypto.randomUUID();
    let keptPhoto = false;
    try {
      if (type.receipt && receipt.photo) {
        const businessId = resolveTenantBusinessId();
        if (!businessId || !branchId) {
          throw new TranslatableError(
            'Select a terminal and sign in before recording cash movements.',
            'cashDrop.errors.notSignedIn',
          );
        }
        await keepReceiptPhoto({ clientEntryId, businessId, branchId, photo: receipt.photo });
        keptPhoto = true;
      }
      const result = await processCashDrawerAction({
        clientEntryId,
        receipt: type.receipt
          ? {
              reference_number: receipt.referenceNumber,
              receipt_name: receipt.receiptName,
              // The History shows no category, so an expense with nothing more
              // to say is described by its category's name.
              description: receipt.description.trim() || (categoryName ?? ''),
            }
          : undefined,
        categoryId: type.category ? categoryId || null : null,
        supplier: type.supplier ? supplier : null,
        goods: type.supplier ? entryGoods(goods, locale) : null,
        action: type.action,
        amountInput: amount,
        // An older server drops a note without a word, so it gets the words as the reason.
        ...(takesNotes ? choice : { reason: choice.note.trim() || choice.reason }),
        requireReason: type.needsReason,
        source: type.source ?? null,
        drawer: { openDrawer, cashDrop, paidOut, paidIn },
        context: {
          branchId,
          terminalId,
          employeeId: Number(employee?.id) || null,
          operatorToken: employee?.operatorToken ?? null,
          activeSessionId,
          origin,
          resolveSessionId: resolveOpenSessionId,
        },
        syncMovement: syncCashMovementWithApi,
        enqueueMovement,
        currency: entryCurrency,
      });
      if (origin !== closeIdentity()) return;
      const message = t(RECORDED_KEY[type.id], {
        // With one currency (or the float) no entry currency is picked, and the
        // amount is in the drawer's own currency, which need not be USD.
        amount: formatCurrency(result.amount, entryCurrency?.code ?? drawerCurrency ?? undefined),
        supplier: supplier?.name ?? '',
      });
      // The entry is saved: a slip that cannot be built only loses the button,
      // and must never reach the catch below, which treats the save as failed.
      let openSlip: (() => void) | null = null;
      try {
        openSlip = slipFor?.(clientEntryId) ?? null;
      } catch {
        openSlip = null;
      }
      const slipAction = openSlip
        ? {
            id: slipToastId(clientEntryId),
            action: { label: t('register.slip.printSlip'), onClick: openSlip },
            duration: SLIP_TOAST_MS,
          }
        : undefined;
      if (result.queued) {
        toast.warning(
          t(keptPhoto ? 'register.receipt.queuedWithPhoto' : 'register.queued', { message }),
          slipAction,
        );
      } else {
        toast.success(message, slipAction);
      }
      setAmount('');
      setChoice(NO_CHOICE);
      setCategoryId('');
      setReceipt(EMPTY_RECEIPT);
      setSupplier(null);
      setGoods(NO_GOODS);
    } catch (error) {
      if (keptPhoto) await forgetReceiptPhoto(clientEntryId).catch(() => undefined);
      if (origin !== closeIdentity()) return;
      toast.error(
        error instanceof NoOpenRegisterSessionError
          ? t('closeSession.noOpenSession')
          : errorText(error, t, 'register.errors.recordFailed'),
      );
    } finally {
      sending.current = false;
      setSubmitting(false);
    }
  };

  return (
    <form onSubmit={(event) => void submit(event)} className="space-y-4">
      {type.supplier && (
        <SupplierPicker value={supplier} onChange={changeSupplier} disabled={submitting} />
      )}
      {entryCurrency && (
        <div className="space-y-2" role="group" aria-label={t('register.currency')}>
          <div className="text-xs text-pos-muted uppercase">{t('register.currency')}</div>
          <div className="flex flex-wrap gap-2">
            {currencies.map((c) => (
              <button
                key={c.code}
                type="button"
                aria-pressed={entryCurrency.code === c.code}
                onClick={() => setPickedCurrency(c.code)}
                className={`h-11 min-w-16 px-3 rounded-lg text-sm font-semibold ${
                  entryCurrency.code === c.code ? 'bg-pos-text text-pos-bg' : 'bg-white/8 text-pos-text'
                }`}
              >
                {c.code}
              </button>
            ))}
          </div>
          {!entryCurrency.isBase && (
            <p className="text-xs text-pos-muted" dir="auto">
              {entryCurrency.rate
                ? t('register.rate', { base: baseCode, rate: entryCurrency.rate, code: entryCurrency.code })
                : t('register.noRate')}
            </p>
          )}
        </div>
      )}
      <div className="space-y-1.5">
        <label htmlFor={amountId} className="block text-xs text-pos-muted uppercase">
          {t('register.amount')}
        </label>
        <input
          id={amountId}
          type="number"
          inputMode="decimal"
          dir="ltr"
          min={0}
          step={entryCurrency ? 10 ** -entryCurrency.minorUnits : 'any'}
          value={amount}
          onChange={(e) => setAmount(e.target.value)}
          className={inputClass}
        />
      </div>
      {type.category && categories.length > 0 && (
        <div className="space-y-1.5">
          <label htmlFor={categoryFieldId} className="block text-xs text-pos-muted uppercase">
            {t('register.category')}
          </label>
          <select
            id={categoryFieldId}
            value={categoryId}
            onChange={(e) => setCategoryId(e.target.value)}
            className={inputClass}
          >
            <option value="">{t('register.chooseCategory')}</option>
            {categories.map((category) => (
              <option key={category.id} value={category.id}>
                {category.name}
              </option>
            ))}
          </select>
        </div>
      )}
      {type.needsReason && (
        <ReasonPicker kind="cash" value={choice} onChange={setChoice} disabled={submitting} />
      )}
      {type.id !== 'float' && (!type.category || type.supplier) && !type.needsReason && (
        <div className="space-y-1.5">
          <label htmlFor={noteId} className="block text-xs text-pos-muted uppercase">
            {t('register.note')}
          </label>
          <input
            id={noteId}
            value={choice.note}
            onChange={(e) => setChoice({ ...choice, note: e.target.value })}
            maxLength={MAX_NOTE_LENGTH}
            className={inputClass}
          />
        </div>
      )}
      {type.supplier && (
        <WhatArrived
          value={goods}
          onChange={setGoods}
          supplier={supplier}
          locationId={branchId}
          currency={entryCurrency?.code ?? drawerCurrency ?? ''}
          disabled={submitting}
        />
      )}
      {type.receipt && (
        <ReceiptFields
          value={receipt}
          onChange={setReceipt}
          onPhotoRefused={(why) =>
            toast.error(t(why === 'size' ? 'register.receipt.tooLarge' : 'register.receipt.notAnImage'))
          }
        />
      )}
      <button
        type="submit"
        disabled={submitting || missingReason}
        className="w-full h-12 rounded-lg bg-pos-text text-pos-bg font-bold disabled:opacity-50"
      >
        {submitting ? t('register.saving') : t('register.save')}
      </button>
    </form>
  );
};

export default RegisterEntryForm;
