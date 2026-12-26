import React, { useState } from 'react';
import { useTranslation } from 'react-i18next';
import ConfirmModal from '../../../shared/components/ConfirmModal';
import ReasonPicker from '../../../shared/components/ReasonPicker';
import { NO_CHOICE, type ReasonChoice } from '../../../shared/services/reasons/reasonChoice';
import { MAX_REJECT_REASON, canReject, isTooLong, rejectReason } from './rejectReason';

interface RejectEntryDialogProps {
  /** What the entry is called, and its amount in its own currency. */
  what: string;
  amount: string;
  hasGoods: boolean;
  online: boolean;
  pending: boolean;
  onReject: (reason: string) => void;
  onClose: () => void;
}

/** Asks why, and says what a rejection does and does not take back. */
const RejectEntryDialog: React.FC<RejectEntryDialogProps> = ({
  what,
  amount,
  hasGoods,
  online,
  pending,
  onReject,
  onClose,
}) => {
  const { t } = useTranslation();
  const [choice, setChoice] = useState<ReasonChoice>(NO_CHOICE);
  const reason = rejectReason(choice, t);
  return (
    <ConfirmModal
      open
      danger
      title={t('register.review.rejectTitle')}
      message={t('register.review.rejectMessage', { what, amount })}
      confirmText={t('register.review.reject')}
      pending={pending}
      confirmDisabled={!online || !canReject(choice, t)}
      onConfirm={() => onReject(reason)}
      onCancel={onClose}
    >
      {!online && (
        <p role="status" className="rounded-lg bg-amber-500/10 px-3 py-2 text-sm text-amber-300">
          {t('register.review.offline')}
        </p>
      )}
      {hasGoods && (
        <p className="rounded-lg bg-amber-500/10 px-3 py-2 text-sm text-amber-300">
          {t('register.review.goodsStay')}
        </p>
      )}
      <ReasonPicker kind="correction" value={choice} onChange={setChoice} disabled={pending} />
      {isTooLong(reason) && (
        <p role="alert" className="text-sm text-amber-300">
          {t('register.review.reasonTooLong', { max: MAX_REJECT_REASON })}
        </p>
      )}
    </ConfirmModal>
  );
};

export default RejectEntryDialog;
