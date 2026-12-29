import { GuideBeside } from '../../../../shared/components/GuideBeside';
import { useTopicAvailable, type GuideTopicId } from '@voxire/guide';
import React, { useId, useRef } from 'react';
import { createPortal } from 'react-dom';
import { useDialogFocus } from '../hooks/useDialogFocus';

interface FormDialogProps {
  open: boolean;
  title: string;
  guide?: GuideTopicId;
  onClose: () => void;
  children: React.ReactNode;
}

/** The card a create form opens in. It scrolls inside when the form is taller than the screen. */
const FormDialog: React.FC<FormDialogProps> = ({ open, guide, title, onClose, children }) => {
  const hasGuide = useTopicAvailable(guide);
  const titleId = useId();
  // Focus starts on the card, not the first field, so a phone does not raise its keyboard.
  const panelRef = useRef<HTMLDivElement>(null);
  const backdropRef = useDialogFocus<HTMLDivElement>({ open, onClose, initialFocusRef: panelRef });

  if (!open) return null;
  // A page slides in on entry, and a moving parent would carry this fixed layer with it.
  // The page container stays still and holds the Operations styles.
  // It limits the width of its direct children, hence `max-w-none!`.
  return createPortal(
    <div
      ref={backdropRef}
      className="fixed inset-0 max-w-none! flex items-center justify-center p-4"
      style={{ background: 'var(--hub-overlay)', zIndex: hasGuide ? 50 : 9999 }}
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
        <GuideBeside guide={guide} className="gap-4 pe-5 min-h-11">
          <h3 id={titleId} className="text-sm font-bold" style={{ color: 'var(--hub-text)' }}>
            {title}
          </h3>
        </GuideBeside>
        {children}
      </div>
    </div>,
    document.getElementById('main-content') ?? document.body
  );
};

export default FormDialog;
