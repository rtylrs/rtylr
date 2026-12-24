import React, { useState } from 'react';
import { toast } from 'sonner';
import { useTranslation } from 'react-i18next';
import { ApiError } from '@voxire/voxie/erp/purchase_order/v1/client';
import { type PurchaseOrder, useReplacePurchaseOrderItems } from './usePurchaseOrders';
import PurchaseOrderLineFields, { EMPTY_LINE, type LineDraft } from './PurchaseOrderLineFields';
import { purchaseOrderLabel } from './purchaseOrderStatusUtils';
import { apiErrorMessage } from '../../shared/lib/apiErrorMessage';

const draftsOf = (order: PurchaseOrder): LineDraft[] => {
  const lines = (order.items ?? []).map((item) => ({
    productId: item.productId ?? '',
    quantityOrdered: String(item.quantityOrdered ?? ''),
    unitCost: String(item.unitCost ?? 0),
  }));
  return lines.length ? lines : [{ ...EMPTY_LINE }];
};

// A line needs a product and a positive quantity; a blank cost is free, as on create.
const isValid = (line: LineDraft): boolean =>
  !!line.productId &&
  Number(line.quantityOrdered) > 0 &&
  (line.unitCost.trim() === '' || Number(line.unitCost) >= 0);

/** Edits the lines of a draft order in place, refusing to save an incomplete line. */
const PurchaseOrderLinesEditor: React.FC<{
  order: PurchaseOrder;
  products: Array<{ id?: string; name?: string }>;
  onClose: () => void;
}> = ({ order, products, onClose }) => {
  const { t } = useTranslation();
  const replace = useReplacePurchaseOrderItems();
  const [lines, setLines] = useState<LineDraft[]>(() => draftsOf(order));
  const [invalid, setInvalid] = useState<ReadonlySet<number>>(new Set());
  const [failure, setFailure] = useState<string | null>(null);

  const save = (): void => {
    const wrong = new Set(lines.flatMap((line, index) => (isValid(line) ? [] : [index])));
    setInvalid(wrong);
    setFailure(wrong.size ? t('erp.purchasing.detail.editIncomplete') : null);
    if (wrong.size) return;
    replace.mutate(
      {
        id: order.id ?? '',
        body: {
          items: lines.map((line) => ({
            productId: line.productId,
            quantityOrdered: Number(line.quantityOrdered),
            unitCost: line.unitCost.trim() ? Number(line.unitCost) : 0,
          })),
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
                : status === 400
                  ? t('erp.purchasing.detail.editTooLarge')
                  : apiErrorMessage(error, t('erp.purchasing.detail.editFailed'))
          );
        },
      }
    );
  };

  return (
    <div className="space-y-2 px-4 pb-4">
      <PurchaseOrderLineFields
        items={lines}
        onChange={(next) => {
          setLines(next);
          setInvalid(new Set());
        }}
        products={products}
        invalid={invalid}
      />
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
