import React, { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import ScreenLayout from '../../layouts/ScreenLayout';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { useCashMovementQueueStore } from '../../shared/stores/cashMovementQueueStore';
import { formatCurrency, formatDate } from '../../shared/utils/format';
import { processCashDrawerAction, type CashDrawerAction } from './cashDrawerWorkflow';
import { syncCashMovementWithApi } from './cashMovementQueueSync';
import { useTerminalContextStore } from '../../shared/stores/terminalContextStore';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import {
  NoOpenRegisterSessionError,
  resolveOpenSessionId,
} from '../close-session/closeSessionWorkflow';
import { errorText } from '../../shared/utils/translatableError';

type MovementType = CashDrawerAction | 'sale' | 'refund';

const ACTIONS: readonly CashDrawerAction[] = ['float', 'drop', 'paid_out', 'paid_in'];

const CashDropScreen: React.FC = () => {
  const { t, i18n } = useTranslation();
  const movements = useCashDrawerStore((s) => s.movements);
  const openingFloat = useCashDrawerStore((s) => s.openingFloat);
  const openDrawer = useCashDrawerStore((s) => s.openDrawer);
  const cashDrop = useCashDrawerStore((s) => s.cashDrop);
  const paidOut = useCashDrawerStore((s) => s.paidOut);
  const paidIn = useCashDrawerStore((s) => s.paidIn);
  const expectedCashFn = useCashDrawerStore((s) => s.expectedCash);
  const expectedCash = useMemo(() => expectedCashFn(), [expectedCashFn, movements, openingFloat]);
  const enqueueMovement = useCashMovementQueueStore((s) => s.enqueue);
  const branchId = useTerminalContextStore((s) => s.locationId);
  const terminalId = useTerminalContextStore((s) => s.terminalId);
  const employee = useEmployeeSessionStore((s) => s.employee);
  const activeSessionId = useRegisterSessionStore((s) => s.activeSession?.id ?? null);
  const drawerSessionId = useCashDrawerStore((s) => s.sessionId);
  const [action, setAction] = useState<CashDrawerAction>('drop');
  const [amount, setAmount] = useState('');
  const [reason, setReason] = useState('');
  const [submitting, setSubmitting] = useState(false);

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
      case 'refund':
        return t('cashDrop.types.refund');
    }
  };

  const successMessage = (recorded: CashDrawerAction, recordedAmount: number): string => {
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
    if (submitting) return;
    setSubmitting(true);
    try {
      const result = await processCashDrawerAction({
        action,
        amountInput: amount,
        reason,
        drawer: { openDrawer, cashDrop, paidOut, paidIn },
        context: {
          branchId,
          terminalId,
          employeeId: Number(employee?.id) || null,
          operatorToken: employee?.operatorToken ?? null,
          activeSessionId: activeSessionId ?? drawerSessionId,
          resolveSessionId: resolveOpenSessionId,
        },
        syncMovement: syncCashMovementWithApi,
        enqueueMovement,
      });
      const message = successMessage(action, result.amount);
      if (result.queued) {
        toast.warning(t('cashDrop.queued', { message }));
      } else {
        toast.success(message);
      }
      setAmount('');
      setReason('');
    } catch (error) {
      toast.error(errorMessage(error));
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <ScreenLayout title={t('cashDrop.title')}>
      <div className="p-5 max-w-3xl space-y-5">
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
        <div className="rounded-xl bg-pos-card border border-pos-border p-4 space-y-3">
          <div className="grid grid-cols-4 gap-2">
            {ACTIONS.map((a) => (
              <button
                key={a}
                onClick={() => setAction(a)}
                className={`h-11 rounded-lg text-xs font-semibold ${
                  action === a ? 'bg-pos-text text-pos-bg' : 'bg-white/8 text-pos-text'
                }`}
              >
                {movementLabel(a)}
              </button>
            ))}
          </div>
          <input
            type="number"
            inputMode="decimal"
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
        </div>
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
                  <span className="text-pos-text">{formatCurrency(m.amount)}</span>
                  <span className="text-pos-muted">{formatDate(m.at, i18n.language)}</span>
                </li>
              ))}
            </ul>
          )}
        </div>
      </div>
    </ScreenLayout>
  );
};

export default CashDropScreen;
