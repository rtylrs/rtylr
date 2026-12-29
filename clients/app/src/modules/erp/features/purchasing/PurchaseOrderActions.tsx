import { GuideBeside } from '../../../../shared/components/GuideBeside';
import React from 'react';
import { toast } from 'sonner';
import { useTranslation } from 'react-i18next';
import {
  type PurchaseOrder,
  useApprovePurchaseOrder,
  useUpdatePurchaseOrderStatus,
} from './usePurchaseOrders';
import { displayPurchaseOrderStatus, purchaseOrderLabel } from './purchaseOrderStatusUtils';
import { canErpPermission } from '../../shared/lib/erpPermissions';
import { apiErrorMessage } from '../../shared/lib/apiErrorMessage';

/**
 * The status actions the purchase order list offers: Approve for a sent order
 * when the member may approve, and Send for a draft when they may change orders. The list and the detail
 * page share them so both offer the same thing.
 */
const PurchaseOrderActions: React.FC<{ order: PurchaseOrder; large?: boolean }> = ({
  order,
  large = false,
}) => {
  const { t } = useTranslation();
  const approveMut = useApprovePurchaseOrder();
  const updateStatusMut = useUpdatePurchaseOrderStatus();
  const canApprove = canErpPermission('erp:purchasing:approve');
  // Sending changes the order, which the server allows only with create.
  const canSend = canErpPermission('erp:purchasing:create');
  const status = displayPurchaseOrderStatus(order.status ?? '');
  const label = purchaseOrderLabel(order);
  const size = large ? 'text-xs px-3 py-2 rounded-lg' : 'text-[10px] px-2 py-1 rounded-md';

  const approve = (): void => {
    approveMut.mutate(order.id ?? '', {
      onSuccess: () => toast.success(t('erp.purchasing.toast.approved', { label })),
      onError: (error) =>
        toast.error(apiErrorMessage(error, t('erp.purchasing.toast.approveFailed', { label }))),
    });
  };

  const send = (): void => {
    updateStatusMut.mutate(
      { id: order.id ?? '', body: { status: 'sent' } },
      {
        onSuccess: () => toast.success(t('erp.purchasing.toast.sent', { label })),
        onError: (error) =>
          toast.error(apiErrorMessage(error, t('erp.purchasing.toast.sendFailed', { label }))),
      }
    );
  };

  return (
    <>
      {status === 'Sent' && canApprove && (
        <GuideBeside guide="erp.order.approve" enabled={large} className="gap-4 pe-5 min-h-11">
          <button
            type="button"
            onClick={approve}
            disabled={approveMut.isPending}
            className={`${size} font-semibold disabled:opacity-50`}
            style={{
              background: 'color-mix(in srgb, var(--erp-info) 15%, transparent)',
              color: 'var(--erp-info)',
            }}
          >
            {t('erp.purchasing.approve')}
          </button>
        </GuideBeside>
      )}
      {status === 'Draft' && canSend && (
        <GuideBeside guide="erp.order.send" enabled={large} className="gap-4 pe-5 min-h-11">
          <button
            type="button"
            onClick={send}
            disabled={updateStatusMut.isPending}
            className={`${size} font-semibold disabled:opacity-50`}
            style={{
              background: 'color-mix(in srgb, var(--erp-accent) 15%, transparent)',
              color: 'var(--erp-accent)',
            }}
          >
            {t('erp.purchasing.send')}
          </button>
        </GuideBeside>
      )}
    </>
  );
};

export default PurchaseOrderActions;
