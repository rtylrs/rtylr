import React from 'react';
import { useTranslation } from 'react-i18next';

interface ConfirmModalProps {
  open: boolean;
  title: string;
  message?: string;
  confirmText?: string;
  cancelText?: string;
  danger?: boolean;
  /** Set while the confirmed action's request is in flight. */
  pending?: boolean;
  /** Set while the dialog is missing something the action needs, such as a reason. */
  confirmDisabled?: boolean;
  onConfirm: () => void;
  onCancel: () => void;
  children?: React.ReactNode;
}

const ConfirmModal: React.FC<ConfirmModalProps> = ({
  open,
  title,
  message,
  confirmText,
  cancelText,
  danger,
  pending = false,
  confirmDisabled = false,
  onConfirm,
  onCancel,
  children,
}) => {
  const { t } = useTranslation();
  if (!open) return null;
  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 backdrop-blur-sm p-4"
      role="dialog"
      aria-modal="true"
    >
      <div className="flex max-h-full w-full max-w-md flex-col rounded-2xl bg-pos-card border border-pos-border p-5 space-y-4">
        <div className="shrink-0">
          <h2 className="text-lg font-bold text-pos-text">{title}</h2>
          {message && <p className="text-sm text-pos-muted mt-1">{message}</p>}
        </div>
        {/* Only the contents scroll, so the buttons stay in reach however long they are. */}
        {children ? (
          <div className="min-h-0 space-y-4 overflow-y-auto overscroll-contain">
            {children}
          </div>
        ) : null}
        <div className="grid shrink-0 grid-cols-2 gap-2">
          <button
            className="h-12 rounded-lg bg-white/10 text-pos-text font-semibold hover:bg-white/20 transition disabled:opacity-50"
            onClick={onCancel}
            disabled={pending}
          >
            {cancelText ?? t('common.cancel')}
          </button>
          <button
            className={`h-12 rounded-lg font-semibold transition disabled:opacity-50 ${
              danger
                ? 'bg-destructive text-white hover:opacity-90'
                : 'bg-pos-text text-pos-bg hover:opacity-90'
            }`}
            onClick={onConfirm}
            disabled={pending || confirmDisabled}
            aria-busy={pending || undefined}
          >
            {confirmText ?? t('common.confirm')}
          </button>
        </div>
      </div>
    </div>
  );
};

export default ConfirmModal;
