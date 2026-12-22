import { closeIdentity } from '../close-session/closeIdentity';
import { useCloseIdentity } from '../close-session/useCloseIdentity';
import React, { useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import { useCashDrawerStore } from '../../shared/stores/cashDrawerStore';
import { useCashMovementQueueStore } from '../../shared/stores/cashMovementQueueStore';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useRegisterSessionStore } from '../../shared/stores/registerSessionStore';
import { useTerminalContextStore } from '../../shared/stores/terminalContextStore';
import type { TillCurrency } from '../../shared/stores/tillCurrencyStore';
import { formatCurrency } from '../../shared/utils/format';
import { errorText } from '../../shared/utils/translatableError';
import { NoOpenRegisterSessionError, resolveOpenSessionId } from '../close-session/closeSessionWorkflow';
import type { EntryCurrency } from './cashDrawerWorkflow';
import { syncCashMovementWithApi } from './cashMovementQueueSync';
import { processCurrencySwap, suggestedSwapAmount } from './currencySwapWorkflow';

interface CurrencySwapFormProps {
  /** The base first, then every other currency the business takes. */
  currencies: TillCurrency[];
  /** The drawer's own currency, the one its expected cash is counted in. */
  drawerCurrency: string | null;
}

function entryCurrency(currency: TillCurrency, baseCode: string, drawerCurrency: string | null): EntryCurrency {
  return {
    code: currency.code,
    minorUnits: currency.minorUnits,
    rate: currency.rate,
    isBase: currency.code === baseCode,
    isDrawerCurrency: currency.code === drawerCurrency,
  };
}

const CurrencyPicker: React.FC<{
  label: string;
  currencies: TillCurrency[];
  value: string;
  onChange: (code: string) => void;
}> = ({ label, currencies, value, onChange }) => (
  <div className="space-y-2" role="group" aria-label={label}>
    <div className="text-xs text-pos-muted uppercase">{label}</div>
    <div className="flex flex-wrap gap-2">
      {currencies.map((c) => (
        <button
          key={c.code}
          type="button"
          aria-pressed={value === c.code}
          onClick={() => onChange(c.code)}
          className={`h-11 min-w-16 px-3 rounded-lg text-xs font-semibold ${
            value === c.code ? 'bg-pos-text text-pos-bg' : 'bg-white/8 text-pos-text'
          }`}
        >
          {c.code}
        </button>
      ))}
    </div>
  </div>
);

/**
 * Changing one currency for another inside the drawer, such as dollars for
 * lira: what leaves the drawer and what comes in, each at the till's rate.
 */
const CurrencySwapForm: React.FC<CurrencySwapFormProps> = ({ currencies, drawerCurrency }) => {
  const { t } = useTranslation();
  const currencySwap = useCashDrawerStore((s) => s.currencySwap);
  const origin = useCloseIdentity();
  const sending = useRef(false);
  const enqueueMovement = useCashMovementQueueStore((s) => s.enqueue);
  const branchId = useTerminalContextStore((s) => s.locationId);
  const terminalId = useTerminalContextStore((s) => s.terminalId);
  const employee = useEmployeeSessionStore((s) => s.employee);
  const activeSessionId = useRegisterSessionStore((s) => s.activeSession?.id ?? null);

  const baseCode = currencies[0]?.code ?? '';
  const firstOut = currencies.find((c) => c.code === drawerCurrency)?.code ?? baseCode;
  const [outCode, setOutCode] = useState(firstOut);
  const [inCode, setInCode] = useState(currencies.find((c) => c.code !== firstOut)?.code ?? '');
  const [outAmount, setOutAmount] = useState('');
  const [inAmount, setInAmount] = useState('');
  const [reason, setReason] = useState('');
  const [submitting, setSubmitting] = useState(false);

  const out = useMemo(() => {
    const found = currencies.find((c) => c.code === outCode) ?? currencies[0];
    return found ? entryCurrency(found, baseCode, drawerCurrency) : null;
  }, [currencies, outCode, baseCode, drawerCurrency]);
  const into = useMemo(() => {
    const found = currencies.find((c) => c.code === inCode);
    return found ? entryCurrency(found, baseCode, drawerCurrency) : null;
  }, [currencies, inCode, baseCode, drawerCurrency]);

  const suggestion = out && into ? suggestedSwapAmount(Number(outAmount), out, into) : null;

  const pickOut = (code: string) => {
    setOutCode(code);
    if (code === inCode) setInCode(outCode);
  };
  const pickIn = (code: string) => {
    setInCode(code);
    if (code === outCode) setOutCode(inCode);
  };

  const submit = async () => {
    if (sending.current || submitting || !out || !into) return;
    sending.current = true;
    setSubmitting(true);
    try {
      const result = await processCurrencySwap({
        out,
        outAmountInput: outAmount,
        into,
        inAmountInput: inAmount,
        reason,
        drawer: { currencySwap },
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
      });
      if (origin !== closeIdentity()) return;
      const message = t('cashDrop.recorded.swap', {
        out: formatCurrency(result.outAmount, out.code),
        in: formatCurrency(result.inAmount, into.code),
      });
      if (result.queued) {
        toast.warning(t('cashDrop.queued', { message }));
      } else {
        toast.success(message);
      }
      setOutAmount('');
      setInAmount('');
      setReason('');
    } catch (error) {
      if (origin !== closeIdentity()) return;
      toast.error(
        error instanceof NoOpenRegisterSessionError
          ? t('closeSession.noOpenSession')
          : errorText(error, t, 'cashDrop.errors.recordFailed')
      );
    } finally {
      sending.current = false;
      setSubmitting(false);
    }
  };

  const inputClass =
    'w-full h-12 px-3 rounded-lg bg-white/8 border border-pos-border text-pos-text text-base outline-none';

  return (
    <div className="space-y-4">
      <div className="space-y-3">
        <CurrencyPicker label={t('cashDrop.swap.out')} currencies={currencies} value={outCode} onChange={pickOut} />
        <input
          type="number"
          inputMode="decimal"
          aria-label={t('cashDrop.swap.outAmount')}
          step={out ? 10 ** -out.minorUnits : undefined}
          placeholder={t('cashDrop.amount')}
          value={outAmount}
          onChange={(e) => setOutAmount(e.target.value)}
          className={inputClass}
        />
      </div>
      <div className="space-y-3">
        <CurrencyPicker label={t('cashDrop.swap.in')} currencies={currencies} value={inCode} onChange={pickIn} />
        <input
          type="number"
          inputMode="decimal"
          aria-label={t('cashDrop.swap.inAmount')}
          step={into ? 10 ** -into.minorUnits : undefined}
          placeholder={t('cashDrop.amount')}
          value={inAmount}
          onChange={(e) => setInAmount(e.target.value)}
          className={inputClass}
        />
        {into && suggestion !== null && (
          <button
            type="button"
            onClick={() => setInAmount(suggestion.toFixed(into.minorUnits))}
            className="min-h-11 text-xs text-pos-muted underline underline-offset-2 text-start"
          >
            {t('cashDrop.swap.atRate', { amount: formatCurrency(suggestion, into.code) })}
          </button>
        )}
      </div>
      <input
        placeholder={t('cashDrop.reason')}
        value={reason}
        onChange={(e) => setReason(e.target.value)}
        className={inputClass}
      />
      <button
        type="button"
        onClick={() => void submit()}
        disabled={submitting}
        className="w-full h-12 rounded-lg bg-pos-text text-pos-bg font-bold disabled:opacity-50"
      >
        {submitting ? t('cashDrop.recording') : t('cashDrop.swap.submit')}
      </button>
    </div>
  );
};

export default CurrencySwapForm;
