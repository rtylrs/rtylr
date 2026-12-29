import type { GuideTopicId } from '@voxire/guide';
import { GuideBeside } from '../../../../shared/components/GuideBeside';
import React, { useEffect, useId, useRef } from 'react';
import { useTranslation } from 'react-i18next';
import { motion } from 'motion/react';
import { X } from 'lucide-react';

interface ModalProps {
  guide?: GuideTopicId;
  open: boolean;
  onClose: () => void;
  title: string;
  children: React.ReactNode;
  width?: number;
  footer?: React.ReactNode;
  /** Takes the focus when the dialog opens, instead of its first control. */
  initialFocus?: React.RefObject<HTMLElement | null>;
}

const Modal: React.FC<ModalProps> = ({
  guide,
  open,
  onClose,
  title,
  children,
  width = 480,
  footer,
  initialFocus,
}) => {
  const { t } = useTranslation('financeCommon');
  const dialogRef = useRef<HTMLDivElement>(null);
  const onCloseRef = useRef(onClose);
  const initialFocusRef = useRef(initialFocus);
  const titleId = useId();
  onCloseRef.current = onClose;
  initialFocusRef.current = initialFocus;

  useEffect(() => {
    if (!open) return;

    const previouslyFocused = document.activeElement as HTMLElement | null;
    const dialog = dialogRef.current;
    const focusableSelector =
      'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

    requestAnimationFrame(() => {
      const firstFocusable = dialog?.querySelector<HTMLElement>(focusableSelector);
      (initialFocusRef.current?.current ?? firstFocusable ?? dialog)?.focus();
    });

    const handleKeyDown = (event: KeyboardEvent) => {
      // A help pop-up renders in a portal and handles its own Tab and Escape.
      const owner =
        event.target instanceof Element ? event.target.closest('[role="dialog"]') : null;
      if (event.defaultPrevented || (owner && owner !== dialog)) return;
      if (event.key === 'Escape') {
        event.preventDefault();
        onCloseRef.current();
        return;
      }

      if (event.key !== 'Tab' || !dialog) return;

      const focusable = Array.from(dialog.querySelectorAll<HTMLElement>(focusableSelector));
      if (focusable.length === 0) {
        event.preventDefault();
        dialog.focus();
        return;
      }

      const firstFocusable = focusable[0];
      const lastFocusable = focusable[focusable.length - 1];
      if (!dialog.contains(document.activeElement)) {
        event.preventDefault();
        (event.shiftKey ? lastFocusable : firstFocusable).focus();
      } else if (event.shiftKey && document.activeElement === firstFocusable) {
        event.preventDefault();
        lastFocusable.focus();
      } else if (!event.shiftKey && document.activeElement === lastFocusable) {
        event.preventDefault();
        firstFocusable.focus();
      }
    };

    document.addEventListener('keydown', handleKeyDown);
    return () => {
      document.removeEventListener('keydown', handleKeyDown);
      if (previouslyFocused?.isConnected) previouslyFocused.focus();
    };
  }, [open]);

  if (!open) return null;
  return (
    <div
      style={{
        position: 'fixed',
        inset: 0,
        zIndex: 50,
        background: 'var(--finance-overlay-strong)',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        backdropFilter: 'blur(4px)',
      }}
      onClick={onClose}
    >
      <motion.div
        ref={dialogRef}
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        tabIndex={-1}
        initial={{ opacity: 0, scale: 0.95, y: 12 }}
        animate={{ opacity: 1, scale: 1, y: 0 }}
        transition={{ duration: 0.2 }}
        onClick={(e) => e.stopPropagation()}
        style={{
          background: 'var(--hub-surface)',
          border: '1px solid var(--hub-border)',
          borderRadius: 16,
          padding: 24,
          width,
          maxWidth: '90vw',
          maxHeight: '90vh',
          overflow: 'auto',
          boxShadow: '0 40px 80px var(--finance-overlay-medium)',
        }}
      >
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            marginBottom: 20,
          }}
        >
          <GuideBeside guide={guide} className="gap-4 pe-5 min-h-11">
            <h2
              id={titleId}
              style={{ margin: 0, fontSize: 16, fontWeight: 700, color: 'var(--hub-text)' }}
            >
              {title}
            </h2>
          </GuideBeside>
          <button
            type="button"
            aria-label={t('financeCommon.closeDialog')}
            onClick={onClose}
            style={{
              background: 'none',
              border: 'none',
              cursor: 'pointer',
              color: 'var(--hub-text-muted)',
              padding: 4,
            }}
          >
            <X size={18} />
          </button>
        </div>
        <div>{children}</div>
        {footer && (
          <div
            style={{
              display: 'flex',
              flexWrap: 'wrap',
              gap: 10,
              marginTop: 24,
              justifyContent: 'flex-end',
            }}
          >
            {footer}
          </div>
        )}
      </motion.div>
    </div>
  );
};

export default Modal;
