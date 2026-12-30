import React, { useState } from 'react';
import { toast } from 'sonner';
import { useTranslation } from 'react-i18next';
import { ApiError } from '@voxire/voxie/erp/purchase_order/v1/client';
import { type PurchaseOrder, useReplacePurchaseOrderItems } from './usePurchaseOrders';
import PurchaseOrderLineFields, {
  EMPTY_LINE,
  purchaseLineValues,
  withZeroCost,
  type LineDraft,
} from './PurchaseOrderLineFields';
import LinesNotice from '../../shared/components/LinesNotice';
import { useDraftLines } from '../../shared/hooks/useDraftLines';
import { purchaseOrderLabel } from './purchaseOrderStatusUtils';
import { apiErrorMessage } from '../../shared/lib/apiErrorMessage';

const draftsOf = (order: PurchaseOrder): LineDraft[] => {
  const lines = (order.items ?? []).map((item) => ({
    productId: item.productId ?? '',
    quantityOrdered: String(item.quantityOrdered ?? ''),
    unitCost: String(item.unitCost ?? 0),
    saved: true,
  }));
  return lines.length ? lines : [{ ...EMPTY_LINE }];
};

// The server's limit on the lines of one order.
const MAX_LINES = 500;

/** Edits the lines of a draft order in place, refusing to save a line that misses something. */
const PurchaseOrderLinesEditor: React.FC<{
  order: PurchaseOrder;
  products: Array<{ id?: string; name?: string }>;
  onClose: () => void;
}> = ({ order, products, onClose }) => {
  const { t } = useTranslation();
  const replace = useReplacePurchaseOrderItems();
  const draft = useDraftLines(() => draftsOf(order), purchaseLineValues, withZeroCost);
  const [failure, setFailure] = useState<string | null>(null);

  const save = (): void => {
    setFailure(null);
    const lines = draft.check();
    if (!lines) return;
    if (lines.length === 0) {
      setFailure(t('erp.purchasing.itemRequired'));
      return;
    }
    if (lines.length > MAX_LINES) {
      setFailure(t('erp.purchasing.detail.editTooMany', { max: MAX_LINES }));
      return;
    }
    replace.mutate(
      {
        id: order.id ?? '',
        body: {
          items: lines.map((line) => {
            const { quantity, cost } = draft.read(line);
            return { productId: line.productId, quantityOrdered: quantity, unitCost: cost };
          }),
        },
      },
      {
        onSuccess: () => {
          toast.success(t('erp.purchasing.detail.editSaved', { label: purchaseOrderLabel(order) }));
          onClose();
        },
        onError: (error) => {
          const status = error instanceof ApiError ? error.statusCode : 0;
          setFailure(
            status === 409
              ? t('erp.purchasing.detail.editNotDraft')
              : status === 404
                ? t('erp.purchasing.detail.editGone')
                : status === 400 && apiErrorMessage(error, '').includes('too large')
                  ? t('erp.purchasing.detail.editTooLarge')
                  : t('erp.purchasing.detail.editFailed')
          );
        },
      }
    );
  };

  return (
    <div className="space-y-2 px-4 pb-4">
      <div ref={draft.linesRef} className="space-y-2">
        <PurchaseOrderLineFields
          items={draft.lines}
          onChange={(next) => {
            draft.setLines(next);
            setFailure(null);
          }}
          products={products}
          decimal={draft.decimal}
        />
      </div>
      <LinesNotice draft={draft} />
      {failure ? (
        <p role="alert" className="text-xs" style={{ color: 'var(--erp-danger)' }}>
          {failure}
        </p>
      ) : null}
      <div className="flex flex-wrap justify-end gap-2">
        <button
          type="button"
          onClick={onClose}
          className="px-3 py-2 rounded-lg text-xs"
          style={{ background: 'var(--hub-hover)', color: 'var(--hub-text-muted)' }}
        >
          {t('erpCommon.cancel')}
        </button>
        <button
          ref={draft.submitRef}
          type="button"
          onClick={save}
          disabled={replace.isPending}
          className="px-3 py-2 rounded-lg text-xs font-semibold disabled:opacity-40"
          style={{ background: 'var(--erp-accent)', color: 'var(--erp-accent-foreground)' }}
        >
          {t('erp.purchasing.detail.editSave')}
        </button>
      </div>
    </div>
  );
};

export default PurchaseOrderLinesEditor;
