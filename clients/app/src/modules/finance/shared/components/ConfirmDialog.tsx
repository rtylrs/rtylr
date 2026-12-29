import type { GuideTopicId } from '@voxire/guide';
import React, { useRef } from 'react';
import { useTranslation } from 'react-i18next';
import Modal from './Modal';
import { ghostBtn, primaryBtn } from '../lib/tokens';
import { AlertTriangle } from 'lucide-react';

interface ConfirmDialogProps {
  guide?: GuideTopicId;
  open: boolean;
  onClose: () => void;
  onConfirm: () => void;
  title: string;
  message: string;
  confirmLabel?: string;
  destructive?: boolean;
  closeOnConfirm?: boolean;
  pending?: boolean;
  /** Puts the first focus on Cancel. */
  focusCancel?: boolean;
}

const ConfirmDialog: React.FC<ConfirmDialogProps> = ({
  guide,
  open,
  onClose,
  onConfirm,
  title,
  message,
  confirmLabel,
  destructive,
  closeOnConfirm = true,
  pending = false,
  focusCancel = false,
}) => {
  const cancelRef = useRef<HTMLButtonElement>(null);
  const { t } = useTranslation('financeCommon');
  return (
    <Modal
      guide={guide}
      open={open}
      onClose={onClose}
      title={title}
      width={400}
      initialFocus={focusCancel ? cancelRef : undefined}
      footer={
        <>
          <button
            ref={cancelRef}
            type="button"
            className="min-h-[44px] sm:min-h-0"
            style={ghostBtn}
            onClick={onClose}
          >
            {t('financeCommon.cancel')}
          </button>
          <button
            type="button"
            className="min-h-[44px] sm:min-h-0"
            disabled={pending}
            style={{
              ...primaryBtn,
              background: destructive ? 'var(--finance-danger)' : primaryBtn.background,
            }}
            onClick={() => {
              onConfirm();
              if (closeOnConfirm) onClose();
            }}
          >
            {confirmLabel ?? t('financeCommon.confirmLabel')}
          </button>
        </>
      }
    >
      <div style={{ display: 'flex', gap: 12, alignItems: 'flex-start' }}>
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            width: 36,
            height: 36,
            borderRadius: 10,
            background: destructive ? 'var(--finance-danger-soft)' : 'var(--finance-warning-soft)',
            color: destructive ? 'var(--finance-danger)' : 'var(--finance-warning)',
            flexShrink: 0,
          }}
        >
          <AlertTriangle size={18} />
        </div>
        <p style={{ margin: 0, fontSize: 13, color: 'var(--hub-text-muted)', lineHeight: 1.5 }}>
          {message}
        </p>
      </div>
    </Modal>
  );
};

export default ConfirmDialog;
