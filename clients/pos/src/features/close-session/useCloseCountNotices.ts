import { useEffect, useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import { useSessionCloseQueueStore } from '../../shared/stores/sessionCloseQueueStore';
import { sameCloseOperator } from './closeIdentity';
import { useCloseIdentity } from './useCloseIdentity';

/** Legacy notices have no verified branch. Financial details belong in authorized History. */
export function useCloseCountNotices() {
  const { t } = useTranslation();
  const identity = useCloseIdentity();
  const receipts = useSessionCloseQueueStore((state) => state.receipts);
  const dismiss = useSessionCloseQueueStore((state) => state.dismissCountNotice);
  const visible = useMemo(
    () => receipts.filter((receipt) => receipt.kind === 'difference' && receipt.scope.kind === 'pin' && sameCloseOperator(receipt.scope)),
    [identity, receipts]
  );

  useEffect(() => {
    for (const { id } of visible) {
      toast.warning(t('closeSession.otherCountTitle'), {
        id,
        duration: Infinity,
        dismissible: false,
        actionButtonStyle: { minWidth: 44, minHeight: 44 },
        action: { label: t('closeSession.otherCountSeen'), onClick: () => dismiss(id) },
      });
    }
    return () => visible.forEach(({ id }) => toast.dismiss(id));
  }, [visible, dismiss, t]);

  return visible;
}
