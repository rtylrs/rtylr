import { closeIdentity } from '../close-session/closeIdentity';
import { useCloseIdentity } from '../close-session/useCloseIdentity';
import React, { useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import ScreenLayout from '../../layouts/ScreenLayout';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { useCashMovementQueueStore } from '../../shared/stores/cashMovementQueueStore';
import { undoState } from '../../shared/stores/undoneEntries';
import UndoMark from '../register/undo/UndoMark';
import { formatCurrency, formatDate } from '../../shared/utils/format';
import {
  processCashDrawerAction,
  type CashDrawerAction,
  type EntryCurrency,
} from './cashDrawerWorkflow';
import { useTillCurrencyStore } from '../../shared/stores/tillCurrencyStore';
import { fetchSessionCash } from '../close-session/sessionCash';
import { syncCashMovementWithApi } from './cashMovementQueueSync';
import { useTerminalContextStore } from '../../shared/stores/terminalContextStore';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import {
  NoOpenRegisterSessionError,
  resolveOpenSessionId,
} from '../close-session/closeSessionWorkflow';
import { errorText } from '../../shared/utils/translatableError';
import CurrencySwapForm from './CurrencySwapForm';

/** The Cash screen has no expense: the Register records those. */
type CashScreenAction = Exclude<CashDrawerAction, 'expense'>;
type ScreenAction = CashScreenAction | 'swap';
type MovementType = ScreenAction | 'sale' | 'change' | 'refund' | 'swap_out' | 'swap_in';

const ACTIONS: readonly CashScreenAction[] = ['drop', 'paid_out', 'paid_in'];

const CashDropScreen: React.FC = () => <CashDropForm key={useCloseIdentity()} />;

const CashDropForm: React.FC = () => {
  const { t, i18n } = useTranslation();
  const movements = useCashDrawerStore((s) => s.movements);
  const cashReadable = useCashDrawerStore((s) => s.cashReadable);
  const openingFloat = useCashDrawerStore((s) => s.openingFloat);
  const openDrawer = useCashDrawerStore((s) => s.openDrawer);
  const cashDrop = useCashDrawerStore((s) => s.cashDrop);
  const paidOut = useCashDrawerStore((s) => s.paidOut);
  const paidIn = useCashDrawerStore((s) => s.paidIn);
  const expectedCashFn = useCashDrawerStore((s) => s.expectedCash);
  const queue = useCashMovementQueueStore((s) => s.queue);
  // An undo that waits, or is refused, changes the figure from the queue.
  const expectedCash = useMemo(() => expectedCashFn(), [expectedCashFn, movements, openingFloat, queue]);
  const enqueueMovement = useCashMovementQueueStore((s) => s.enqueue);
  const branchId = useTerminalContextStore((s) => s.locationId);
  const terminalId = useTerminalContextStore((s) => s.terminalId);
  const employee = useEmployeeSessionStore((s) => s.employee);
  const activeSessionId = useRegisterSessionStore((s) => s.activeSession?.id ?? null);
  const origin = useCloseIdentity();
  const sending = useRef(false);
  const [action, setAction] = useState<ScreenAction>('drop');
  const [amount, setAmount] = useState('');
  const [reason, setReason] = useState('');
  const [submitting, setSubmitting] = useState(false);
  const tillCurrencies = useTillCurrencyStore((s) => s.currencies);
  const refreshTillCurrencies = useTillCurrencyStore((s) => s.refresh);
  const storedDrawerCurrency = useTillCurrencyStore((s) => s.drawerCurrency);
  // The session's own currency as the server counts it; before the first
  // read, the business base.
  const drawerCurrency = storedDrawerCurrency ?? tillCurrencies[0]?.code ?? null;
  const [pickedCurrency, setPickedCurrency] = useState<string | null>(null);

  useEffect(() => {
    // Offline the last currencies and rates stay, so an entry made now keeps
    // the rate the till had.
    refreshTillCurrencies().catch(() => undefined);
    // Reading the session's cash remembers the drawer's currency.
    fetchSessionCash().catch(() => undefined);
  }, [refreshTillCurrencies]);

  // The cashier picks a currency only when the business takes more than one;
  // otherwise the entry is in the location's own, as before.
  const offersCurrencies = tillCurrencies.length > 1 && action !== 'float' && action !== 'swap';
  // A swap needs a second currency to change into.
  const actions: readonly ScreenAction[] = tillCurrencies.length > 1 ? [...ACTIONS, 'swap'] : ACTIONS;
  const entryCurrency = useMemo<EntryCurrency | null>(() => {
    if (!offersCurrencies) return null;
    const fallback =
      tillCurrencies.find((c) => c.code === drawerCurrency) ?? tillCurrencies[0];
    const picked = tillCurrencies.find((c) => c.code === pickedCurrency) ?? fallback;
    return {
      code: picked.code,
      minorUnits: picked.minorUnits,
      rate: picked.rate,
      isBase: picked.code === tillCurrencies[0].code,
      isDrawerCurrency: picked.code === drawerCurrency,
    };
  }, [offersCurrencies, tillCurrencies, pickedCurrency, drawerCurrency]);
  const baseCode = tillCurrencies[0]?.code ?? '';

  const movementLabel = (type: MovementType): string => {
    switch (type) {
      case 'float':
        return t('cashDrop.types.float');
      case 'drop':
        return t('cashDrop.types.drop');
      case 'paid_out':
        return t('cashDrop.types.paidOut');
      case 'paid_in':
        return t('cashDrop.types.paidIn');
      case 'sale':
        return t('cashDrop.types.sale');
      case 'change':
        return t('cashDrop.types.change');
      case 'refund':
        return t('cashDrop.types.refund');
      case 'swap':
        return t('cashDrop.types.swap');
      case 'swap_out':
        return t('cashDrop.types.swapOut');
      case 'swap_in':
        return t('cashDrop.types.swapIn');
    }
  };

  const successMessage = (recorded: CashScreenAction, recordedAmount: number): string => {
    switch (recorded) {
      case 'float':
        return t('cashDrop.recorded.float', { amount: formatCurrency(recordedAmount) });
      case 'drop':
        return t('cashDrop.recorded.drop');
      case 'paid_out':
        return t('cashDrop.recorded.paidOut');
      case 'paid_in':
        return t('cashDrop.recorded.paidIn');
    }
  };

  const errorMessage = (error: unknown): string => {
    if (error instanceof NoOpenRegisterSessionError) return t('closeSession.noOpenSession');
    return errorText(error, t, 'cashDrop.errors.recordFailed');
  };

  const submit = async () => {
    if (sending.current || submitting || action === 'swap') return;
    const recorded: CashDrawerAction = action;
    sending.current = true;
    setSubmitting(true);
    try {
      const result = await processCashDrawerAction({
        action: recorded,
        amountInput: amount,
        reason,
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
      const message = successMessage(recorded, result.amount);
      if (result.queued) {
        toast.warning(t('cashDrop.queued', { message }));
      } else {
        toast.success(message);
      }
      setAmount('');
      setReason('');
    } catch (error) {
      if (origin === closeIdentity()) toast.error(errorMessage(error));
    } finally {
      sending.current = false;
      setSubmitting(false);
    }
  };

  return (
    <ScreenLayout title={<span className="block whitespace-normal">{t('cashDrop.title')}</span>}>
      <div className="p-5 max-w-3xl space-y-5">
        {cashReadable && openingFloat != null && expectedCash != null && (
          <div className="grid grid-cols-2 gap-3">
            <div className="p-4 rounded-xl bg-pos-card border border-pos-border">
              <div className="text-xs text-pos-muted uppercase">{t('cashDrop.openingFloat')}</div>
              <div className="text-2xl font-bold text-pos-text">{formatCurrency(openingFloat)}</div>
            </div>
            <div className="p-4 rounded-xl bg-pos-card border border-pos-border">
              <div className="text-xs text-pos-muted uppercase">{t('cashDrop.expectedCash')}</div>
              <div className="text-2xl font-bold text-pos-text">{formatCurrency(expectedCash)}</div>
            </div>
          </div>
        )}
        <div className="rounded-xl bg-pos-card border border-pos-border p-4 space-y-3">
          <div className={`grid gap-2 ${actions.length > 4 ? 'grid-cols-3 sm:grid-cols-5' : 'grid-cols-4'}`}>
            {actions.map((a) => (
              <button
                key={a}
                type="button"
                aria-pressed={action === a}
                onClick={() => setAction(a)}
                className={`h-11 rounded-lg text-xs font-semibold ${
                  action === a ? 'bg-pos-text text-pos-bg' : 'bg-white/8 text-pos-text'
                }`}
              >
                {movementLabel(a)}
              </button>
            ))}
          </div>
          {action === 'swap' ? (
            <CurrencySwapForm currencies={tillCurrencies} drawerCurrency={drawerCurrency} />
          ) : (
          <>
          {entryCurrency && (
            <div className="space-y-2">
              <div className="text-xs text-pos-muted uppercase">{t('cashDrop.currency')}</div>
              <div className="flex flex-wrap gap-2">
                {tillCurrencies.map((c) => (
                  <button
                    key={c.code}
                    type="button"
                    aria-pressed={entryCurrency.code === c.code}
                    onClick={() => setPickedCurrency(c.code)}
                    className={`h-11 min-w-16 px-3 rounded-lg text-xs font-semibold ${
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
                    ? t('cashDrop.rate', { base: baseCode, rate: entryCurrency.rate, code: entryCurrency.code })
                    : t('cashDrop.noRate')}
                </p>
              )}
            </div>
          )}
          <input
            type="number"
            inputMode="decimal"
            step={entryCurrency ? 10 ** -entryCurrency.minorUnits : undefined}
            placeholder={t('cashDrop.amount')}
            value={amount}
            onChange={(e) => setAmount(e.target.value)}
            className="w-full h-12 px-3 rounded-lg bg-white/8 border border-pos-border text-pos-text outline-none"
          />
          {action !== 'float' && (
            <input
              placeholder={t('cashDrop.reason')}
              value={reason}
              onChange={(e) => setReason(e.target.value)}
              className="w-full h-12 px-3 rounded-lg bg-white/8 border border-pos-border text-pos-text outline-none"
            />
          )}
          <button
            onClick={() => void submit()}
            disabled={submitting}
            className="w-full h-12 rounded-lg bg-pos-text text-pos-bg font-bold disabled:opacity-50"
          >
            {submitting ? t('cashDrop.recording') : t('cashDrop.record')}
          </button>
          </>
          )}
        </div>
        {cashReadable && (
          <div>
            <h2 className="text-sm font-bold text-pos-text mb-2">{t('cashDrop.recentMovements')}</h2>
            {movements.length === 0 ? (
              <p className="text-xs text-pos-muted">{t('cashDrop.noMovements')}</p>
            ) : (
              <ul className="space-y-1.5">
                {movements.slice(0, 20).map((m) => (
                  <li
                    key={m.id}
                    className="flex items-center justify-between p-2 rounded-lg bg-white/5 border border-pos-border text-xs"
                  >
                    <span className="uppercase text-pos-muted">{movementLabel(m.type)}</span>
                    <span className="text-pos-text">
                      {m.currency ? formatCurrency(m.amount, m.currency) : formatCurrency(m.amount)}
                    </span>
                    <span className="text-pos-muted">{formatDate(m.at, i18n.language)}</span>
                    <UndoMark state={undoState(m, queue)} />
                  </li>
                ))}
              </ul>
            )}
          </div>
        )}
      </div>
    </ScreenLayout>
  );
};

export default CashDropScreen;
