import { createOneKitClient } from '@voxire/api';
import { OrderDiscountServiceClient } from '@voxire/voxie/pos/orders/discounts/v1/client';
import React, { useState } from 'react';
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

const orderDiscountClient = createOneKitClient(OrderDiscountServiceClient, 'pos');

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
  const [submitting, setSubmitting] = useState(false);

  const submit = async () => {
    if (submitting) return;
    setSubmitting(true);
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
      await orderDiscountClient.discountOrder(request.payload);
      toast.success(t('discount.applied'));
      navigate(-1);
    } catch (error) {
      toast.error(errorText(error, t, 'discount.failed'));
    } finally {
      setSubmitting(false);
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
