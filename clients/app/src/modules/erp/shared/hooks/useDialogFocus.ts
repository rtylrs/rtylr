import { useEffect, useRef, type RefObject } from 'react';

const FOCUSABLE_SELECTOR = [
  'a[href]',
  'area[href]',
  'button:not([disabled])',
  'input:not([disabled])',
  'select:not([disabled])',
  'textarea:not([disabled])',
  '[contenteditable="true"]',
  '[tabindex]:not([tabindex="-1"])',
].join(',');

const getFocusableElements = (container: HTMLElement): HTMLElement[] =>
  Array.from(container.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR)).filter(
    (element) => element.getAttribute('aria-hidden') !== 'true'
  );

/** Whether a select's list is showing. Browsers without `:open` reject the selector. */
const isOpenSelect = (element: Element | null): boolean => {
  if (!(element instanceof HTMLSelectElement)) return false;
  try {
    return element.matches(':open');
  } catch {
    return false;
  }
};

interface UseDialogFocusOptions {
  open: boolean;
  onClose: () => void;
  initialFocusRef?: RefObject<HTMLElement | null>;
}

/** Keeps keyboard focus inside an open transient surface and restores its trigger on close. */
export const useDialogFocus = <T extends HTMLElement = HTMLElement>({
  open,
  onClose,
  initialFocusRef,
}: UseDialogFocusOptions): RefObject<T | null> => {
  const containerRef = useRef<T>(null);
  const onCloseRef = useRef(onClose);
  const restoreFocusRef = useRef<HTMLElement | null>(null);

  useEffect(() => {
    onCloseRef.current = onClose;
  }, [onClose]);

  useEffect(() => {
    if (!open) return;

    const container = containerRef.current;
    if (!container) return;

    restoreFocusRef.current =
      document.activeElement instanceof HTMLElement ? document.activeElement : null;

    const initialFocus = initialFocusRef?.current;
    const focusable = getFocusableElements(container);
    (initialFocus && container.contains(initialFocus)
      ? initialFocus
      : focusable[0] || container
    ).focus();

    const handleKeyDown = (event: KeyboardEvent): void => {
      if (event.key === 'Escape') {
        // Escape belongs to the top layer: a dialog above this one has already
        // used it, and an open select list closes by itself.
        if (event.defaultPrevented || isOpenSelect(document.activeElement)) return;
        event.preventDefault();
        event.stopPropagation();
        onCloseRef.current();
        return;
      }

      if (event.key !== 'Tab') return;

      // A dialog opened on top keeps its own Tab order.
      const activeDialog = document.activeElement?.closest('[role="dialog"]');
      if (activeDialog && !activeDialog.contains(container) && !container.contains(activeDialog))
        return;

      const currentFocusable = getFocusableElements(container);
      if (currentFocusable.length === 0) {
        event.preventDefault();
        container.focus();
        return;
      }

      const first = currentFocusable[0];
      const last = currentFocusable[currentFocusable.length - 1];
      const activeElement = document.activeElement;

      // The dialog itself can hold focus without being a stop, so going back from it wraps too.
      const onStop = currentFocusable.some((element) => element === activeElement);

      if (event.shiftKey && (activeElement === first || !onStop)) {
        event.preventDefault();
        last.focus();
      } else if (
        !event.shiftKey &&
        (activeElement === last || !container.contains(activeElement))
      ) {
        event.preventDefault();
        first.focus();
      }
    };

    document.addEventListener('keydown', handleKeyDown);

    return () => {
      document.removeEventListener('keydown', handleKeyDown);
      const restoreFocus = restoreFocusRef.current;
      restoreFocusRef.current = null;
      if (restoreFocus?.isConnected) restoreFocus.focus();
    };
  }, [initialFocusRef, open]);

  return containerRef;
};
