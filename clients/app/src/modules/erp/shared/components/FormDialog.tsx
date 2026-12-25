import React, { useId, useRef } from 'react';
import { useDialogFocus } from '../hooks/useDialogFocus';

interface FormDialogProps {
  open: boolean;
  title: string;
  onClose: () => void;
  children: React.ReactNode;
}

/** The card a create form opens in. It scrolls inside when the form is taller than the screen. */
const FormDialog: React.FC<FormDialogProps> = ({ open, title, onClose, children }) => {
  const titleId = useId();
  // Focus starts on the card, not the first field, so a phone does not raise its keyboard.
  const panelRef = useRef<HTMLDivElement>(null);
  const backdropRef = useDialogFocus<HTMLDivElement>({ open, onClose, initialFocusRef: panelRef });

  if (!open) return null;
  return (
    <div
      ref={backdropRef}
      className="fixed inset-0 flex items-center justify-center p-4"
      style={{ background: 'var(--hub-overlay)', zIndex: 9999 }}
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div
        ref={panelRef}
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        tabIndex={-1}
        className="max-h-[calc(100dvh-2rem)] w-full space-y-4 overflow-y-auto overscroll-contain rounded-xl p-6 outline-none sm:w-80"
        style={{ background: 'var(--hub-card)', border: '1px solid var(--hub-border)' }}
      >
        <h3 id={titleId} className="text-sm font-bold" style={{ color: 'var(--hub-text)' }}>
          {title}
        </h3>
        {children}
      </div>
    </div>
  );
};

export default FormDialog;
