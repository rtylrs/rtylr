import React, { useId, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import { resolveTenantBusinessId } from '@voxire/api';
import ReasonPicker from '../../../shared/components/ReasonPicker';
import {
  MAX_NOTE_LENGTH,
  NO_CHOICE,
  choiceReady,
  type ReasonChoice,
} from '../../../shared/services/reasons/reasonChoice';
import { useEmployeeSessionStore } from '../../../shared/stores/employeeSessionStore';
import { useStockPickStore, type StockProduct, type StockStaff } from '../../../shared/stores/stockPickStore';
import { useTerminalContextStore } from '../../../shared/stores/terminalContextStore';
import { errorText } from '../../../shared/utils/translatableError';
import { closeIdentity } from '../../close-session/closeIdentity';
import { useCloseIdentity } from '../../close-session/useCloseIdentity';
import type { StockUseKind } from '../registerTypes';
import OrderPicker from './OrderPicker';
import ProductPicker from './ProductPicker';
import { USE_REASONS, buildStockUse } from './stockUseEntry';
import { recordStockUse } from './stockUseSync';

const RECORDED_KEY: Record<StockUseKind, string> = {
  waste: 'register.recorded.waste',
  staff_meal: 'register.recorded.staffMeal',
  used_in_service: 'register.recorded.usedInService',
};

const NOBODY: StockStaff[] = [];

const inputClass =
  'w-full h-12 px-3 rounded-lg bg-white/8 border border-pos-border text-pos-text text-base outline-none focus:border-pos-text';

/** Records what left the stock without a sale. No cash moves, so it needs no open drawer. */
const StockUseForm: React.FC<{ kind: StockUseKind }> = ({ kind }) => {
  const { t } = useTranslation();
  const origin = useCloseIdentity();
  const locationId = useTerminalContextStore((s) => s.locationId);
  const employee = useEmployeeSessionStore((s) => s.employee);
  const staff = useStockPickStore((s) => (s.locationId === locationId ? s.staff : NOBODY));
  const [product, setProduct] = useState<StockProduct | null>(null);
  const [quantity, setQuantity] = useState('');
  const [choice, setChoice] = useState<ReasonChoice>(NO_CHOICE);
  const [staffId, setStaffId] = useState('');
  const [orderId, setOrderId] = useState('');
  const [saving, setSaving] = useState(false);
  const sending = useRef(false);
  const id = useId();
  const reasons = USE_REASONS[kind];
  const ready =
    product !== null &&
    quantity !== '' &&
    (!reasons || choiceReady(choice)) &&
    (kind !== 'staff_meal' || staffId !== '');

  const submit = async (event: React.FormEvent): Promise<void> => {
    event.preventDefault();
    if (sending.current || !ready) return;
    sending.current = true;
    setSaving(true);
    try {
      const entry = buildStockUse({
        kind,
        businessId: resolveTenantBusinessId(),
        locationId,
        operatorToken: employee?.operatorToken ?? null,
        employeeId: employee?.id,
        cashierName: employee?.name,
        product,
        quantityInput: quantity,
        choice,
        staff: staff.find((member) => member.userId === staffId) ?? null,
        orderId,
      });
      const { queued } = await recordStockUse(entry);
      if (origin !== closeIdentity()) return;
      const message = t(RECORDED_KEY[kind], {
        what: [String(entry.request.quantity), entry.unit, entry.productName].filter(Boolean).join(' '),
      });
      if (queued) toast.warning(t('register.queued', { message }));
      else toast.success(message);
      setProduct(null);
      setQuantity('');
      setChoice(NO_CHOICE);
      setStaffId('');
      setOrderId('');
    } catch (error) {
      if (origin === closeIdentity()) toast.error(errorText(error, t, 'register.errors.recordFailed'));
    } finally {
      sending.current = false;
      setSaving(false);
    }
  };

  return (
    <form onSubmit={(event) => void submit(event)} className="space-y-4">
      <ProductPicker value={product} onChange={setProduct} disabled={saving} />
      <div className="space-y-1.5">
        <label htmlFor={`${id}-quantity`} className="block text-xs text-pos-muted uppercase">
          {t('register.stock.quantity')}
        </label>
        <div className="flex items-center gap-3">
          <input
            id={`${id}-quantity`}
            type="number"
            inputMode="decimal"
            dir="ltr"
            min={0}
            step="any"
            value={quantity}
            disabled={saving}
            onChange={(event) => setQuantity(event.target.value)}
            className={inputClass}
          />
          {product?.unit && <bdi className="shrink-0 text-sm text-pos-muted">{product.unit}</bdi>}
        </div>
      </div>
      {kind === 'staff_meal' && (
        <div className="space-y-1.5">
          <label htmlFor={`${id}-staff`} className="block text-xs text-pos-muted uppercase">
            {t('register.stock.staff')}
          </label>
          <select
            id={`${id}-staff`}
            value={staffId}
            disabled={saving}
            onChange={(event) => setStaffId(event.target.value)}
            className={inputClass}
          >
            <option value="">{t('register.stock.chooseStaff')}</option>
            {staff.map((member) => (
              <option key={member.userId} value={member.userId}>
                {member.name}
              </option>
            ))}
          </select>
          {staff.length === 0 && (
            <p role="status" className="text-xs text-pos-muted">
              {t('register.stock.noStaff')}
            </p>
          )}
        </div>
      )}
      {kind === 'used_in_service' && <OrderPicker value={orderId} onChange={setOrderId} disabled={saving} />}
      {reasons ? (
        <ReasonPicker kind={reasons} value={choice} onChange={setChoice} disabled={saving} />
      ) : (
        <div className="space-y-1.5">
          <label htmlFor={`${id}-note`} className="block text-xs text-pos-muted uppercase">
            {t('register.note')}
          </label>
          <input
            id={`${id}-note`}
            value={choice.note}
            disabled={saving}
            maxLength={MAX_NOTE_LENGTH}
            onChange={(event) => setChoice({ ...choice, note: event.target.value })}
            className={inputClass}
          />
        </div>
      )}
      <button
        type="submit"
        disabled={saving || !ready}
        className="w-full h-12 rounded-lg bg-pos-text text-pos-bg font-bold disabled:opacity-50"
      >
        {saving ? t('register.saving') : t('register.save')}
      </button>
    </form>
  );
};

export default StockUseForm;
