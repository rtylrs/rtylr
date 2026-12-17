import { useRef, useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { ConfirmDialog } from '../components/dash/ConfirmDialog';

interface DiscardGuardOptions {
  /** Whether closing now would lose something the person entered. */
  hasInput: () => boolean;
  /** Closes the form and drops what was entered. */
  onDiscard: () => void;
}

interface DiscardGuard {
  /** Closes at once when nothing was entered, and asks first otherwise. */
  requestClose: () => void;
  /** Render this next to the form's dialog. */
  discardPrompt: ReactNode;
}

/**
 * The "ask before losing" rule for form dialogs. Use `requestClose` for the
 * ways out that are easy to hit by accident: Escape, the X and a click outside.
 */
export function useDiscardGuard({ hasInput, onDiscard }: DiscardGuardOptions): DiscardGuard {
  const { t } = useTranslation();
  const [asking, setAsking] = useState(false);
  const focusedRef = useRef<Element | null>(null);

  return {
    requestClose: () => {
      if (!hasInput()) {
        onDiscard();
        return;
      }
      focusedRef.current = document.activeElement;
      setAsking(true);
    },
    discardPrompt: (
      <ConfirmDialog
        open={asking}
        onOpenChange={setAsking}
        title={t('common.discardInput.title')}
        description={t('common.discardInput.description')}
        confirmLabel={t('common.discardInput.discard')}
        cancelLabel={t('common.discardInput.keepEditing')}
        destructive
        onConfirm={onDiscard}
        onCloseAutoFocus={(event) => {
          // Back to the field the person was in, when the form is still there.
          const focused = focusedRef.current;
          if (!(focused instanceof HTMLElement) || !focused.isConnected) return;
          event.preventDefault();
          focused.focus();
        }}
      />
    ),
  };
}
