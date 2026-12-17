import { useEffect, useRef, useState, type ReactNode, type RefObject } from 'react';
import { useTranslation } from 'react-i18next';
import { ConfirmDialog } from '../components/dash/ConfirmDialog';

interface DiscardGuardOptions {
  /** Whether closing now would lose something the person entered. */
  hasInput: () => boolean;
  /** Closes the form and drops what was entered. */
  onDiscard: () => void;
  /** Gets the focus after "Keep editing" when the field that had it was rebuilt. */
  fallbackFocusRef?: RefObject<HTMLElement | null>;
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
export function useDiscardGuard({
  hasInput,
  onDiscard,
  fallbackFocusRef,
}: DiscardGuardOptions): DiscardGuard {
  const { t } = useTranslation();
  const [asking, setAsking] = useState(false);
  const focusedRef = useRef<Element | null>(null);
  // A press moves the focus to the X or the backdrop before the click arrives,
  // so the field the person was in is read when the press starts.
  const beforePressRef = useRef<Element | null>(null);
  useEffect(() => {
    const onPointerDown = (): void => {
      beforePressRef.current = document.activeElement;
    };
    const onKeyDown = (): void => {
      beforePressRef.current = null;
    };
    window.addEventListener('pointerdown', onPointerDown, true);
    window.addEventListener('keydown', onKeyDown, true);
    return () => {
      window.removeEventListener('pointerdown', onPointerDown, true);
      window.removeEventListener('keydown', onKeyDown, true);
    };
  }, []);

  return {
    requestClose: () => {
      if (!hasInput()) {
        onDiscard();
        return;
      }
      focusedRef.current = beforePressRef.current ?? document.activeElement;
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
          const previous = focusedRef.current;
          const focused = previous?.isConnected ? previous : fallbackFocusRef?.current;
          if (!(focused instanceof HTMLElement)) return;
          event.preventDefault();
          focused.focus();
        }}
      />
    ),
  };
}
