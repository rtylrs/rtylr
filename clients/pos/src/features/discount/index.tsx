import React, { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useNavigate, useParams } from 'react-router-dom';
import { toast } from 'sonner';
import { FLAG_KEYS, useFeatureFlag } from '@voxire/config';
import ScreenLayout from '../../layouts/ScreenLayout';
import ReasonPicker from '../../shared/components/ReasonPicker';
import {
  NO_CHOICE,
  choicePayload,
  choiceReady,
  type ReasonChoice,
} from '../../shared/services/reasons/reasonChoice';
import ManagerRequired from '../../shared/components/ManagerRequired';
import { useCapabilities } from '../../shared/hooks/useCapabilities';
import { formatCurrency } from '../../shared/utils/format';
import { buildDiscountRequest, type DiscountMode } from './discountWorkflow';
import { errorText } from '../../shared/utils/translatableError';
import { useCartStore } from '../../shared/stores/cartStore';
import { useOrderDiscountStore } from '../../shared/stores/orderDiscountStore';
import { useDiscountOrder } from './useDiscountOrder';

const DiscountScreen: React.FC = () => {
  const { t } = useTranslation();
  const { orderId } = useParams<{ orderId: string }>();
  const navigate = useNavigate();
  const { canApplyDiscount, maxDiscountPct, discountLimitZero } = useCapabilities();
  const [mode, setMode] = useState<DiscountMode>('percent');
  const [value, setValue] = useState('');
  const [reason, setReason] = useState('');
  // With the Register on, the reason comes from the owner's list, with a note.
  const reasonLists = useFeatureFlag(FLAG_KEYS.APP_POS_REGISTER);
  const [choice, setChoice] = useState<ReasonChoice>(NO_CHOICE);
  const submitting = useOrderDiscountStore((s) => s.sending);
  const { known, failed, unsaved, read, send } = useDiscountOrder(orderId);

  // Leaving while a discount is sent must not go back a second time.
  const mounted = useRef(false);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const submit = async () => {
    if (useOrderDiscountStore.getState().sending) return;
    try {
      const request = buildDiscountRequest({
        orderId,
        mode,
        valueInput: value,
        ...(reasonLists ? choicePayload(choice) : { reason }),
      });
      // Enforce the operator's discount ceiling for percent discounts.
      if (mode === 'percent' && (request.payload.discountValue ?? 0) > maxDiscountPct) {
        toast.error(t('discount.limit', { limit: maxDiscountPct }));
        return;
      }
      if (await send(request.payload)) {
        const { serverOrderId, total, tipAmount } = useCartStore.getState();
        toast.success(
          String(serverOrderId) === orderId
            ? t('discount.appliedTotal', { total: formatCurrency(total() - tipAmount) })
            : t('discount.applied')
        );
      } else {
        toast.warning(t('discount.totalUnread'));
      }
      if (mounted.current) navigate(-1);
    } catch (error) {
      toast.error(errorText(error, t, 'discount.failed'));
    }
  };

  const discountPreview = Number(value);
  const canSubmit = Number.isFinite(discountPreview) && discountPreview > 0;
  const shownValue = Number.isFinite(discountPreview) ? discountPreview : 0;
  const valueLabel = mode === 'percent' ? `${shownValue}%` : formatCurrency(shownValue);

  return (
    <ScreenLayout
      title={t('discount.title')}
      subtitle={orderId ? t('orders.orderNumber', { number: orderId }) : t('pos.order.title')}
    >
      <div className="p-5 max-w-md space-y-5">
        {!canApplyDiscount ? (
          <>
            {discountLimitZero && (
              <p role="status" className="rounded-lg border border-amber-500/40 bg-amber-500/10 p-3 text-sm text-amber-300">
                {t('pinSettings.zeroLimit')}
              </p>
            )}
            <ManagerRequired action={t('discount.managerAction')} />
          </>
        ) : (
          <>
            {known && (
              <dl className="rounded-lg border border-pos-border p-3 space-y-1 text-sm">
                <div className="flex justify-between text-pos-muted">
                  <dt>{t('discount.soFar')}</dt>
                  <dd>{formatCurrency(known.discount)}</dd>
                </div>
                <div className="flex justify-between font-bold text-pos-text">
                  <dt>{t('discount.totalNow')}</dt>
                  <dd>{formatCurrency(known.total)}</dd>
                </div>
              </dl>
            )}
            {!known && !failed && !unsaved && !submitting && (
              <p role="status" className="text-sm text-pos-muted">{t('discount.reading')}</p>
            )}
            {failed && (
              <div role="alert" className="rounded-lg border border-amber-500/40 bg-amber-500/10 p-3 space-y-2 text-sm text-amber-300">
                <p>{t('discount.readFailed')}</p>
                <button
                  type="button"
                  onClick={() => void read()}
                  disabled={submitting}
                  className="h-11 px-4 rounded-lg bg-white/8 font-semibold text-pos-text"
                >
                  {t('discount.readAgain')}
                </button>
              </div>
            )}
            <div className="grid grid-cols-2 gap-2">
              <button
                onClick={() => setMode('percent')}
                className={`h-14 rounded-lg font-semibold ${
                  mode === 'percent' ? 'bg-pos-text text-pos-bg' : 'bg-white/8 text-pos-text'
                }`}
              >
                {t('discount.percent')}
              </button>
              <button
                onClick={() => setMode('flat')}
                className={`h-14 rounded-lg font-semibold ${
                  mode === 'flat' ? 'bg-pos-text text-pos-bg' : 'bg-white/8 text-pos-text'
                }`}
              >
                {t('discount.flat')}
              </button>
            </div>
            <div>
              <label htmlFor="discount-value" className="text-xs text-pos-muted">
                {mode === 'percent' ? t('discount.percentLabel') : t('discount.amount')}
              </label>
              <input
                id="discount-value"
                type="number"
                inputMode="decimal"
                value={value}
                onChange={(e) => setValue(e.target.value)}
                placeholder={mode === 'percent' ? '10' : '5.00'}
                className="w-full h-12 mt-1 px-4 rounded-lg bg-white/8 border border-pos-border text-pos-text outline-none focus:border-white/25"
              />
            </div>
            {reasonLists ? (
              <ReasonPicker kind="discount" value={choice} onChange={setChoice} disabled={submitting} />
            ) : (
              <div>
                <label htmlFor="discount-reason" className="text-xs text-pos-muted">
                  {t('discount.reason')}
                </label>
                <input
                  id="discount-reason"
                  type="text"
                  value={reason}
                  onChange={(e) => setReason(e.target.value)}
                  placeholder={t('discount.reasonPlaceholder')}
                  maxLength={200}
                  className="w-full h-12 mt-1 px-4 rounded-lg bg-white/8 border border-pos-border text-pos-text outline-none focus:border-white/25"
                />
              </div>
            )}
            <button
              onClick={() => void submit()}
              disabled={
                !canSubmit ||
                submitting ||
                (!known && !unsaved) ||
                (mode === 'percent' && discountPreview > 100) ||
                (reasonLists && !choiceReady(choice))
              }
              className="w-full h-14 rounded-xl bg-pos-text text-pos-bg font-bold disabled:opacity-50"
            >
              {submitting
                ? t('discount.applyingValue', { value: valueLabel })
                : t('discount.applyValue', { value: valueLabel })}
            </button>
          </>
        )}
      </div>
    </ScreenLayout>
  );
};

export default DiscountScreen;
