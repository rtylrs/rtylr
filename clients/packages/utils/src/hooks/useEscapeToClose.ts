import { useEffect, useRef, type RefObject } from "react";

// The lists and pickers that are open now, the last one opened at the end.
const openLayers: symbol[] = [];

/** Whether the focus is in a dialog that does not hold the list or picker. */
function isFocusInAnotherDialog(container: Element | null): boolean {
  const dialog = document.activeElement?.closest('[role="dialog"]');
  if (!dialog || !container) return false;
  return !dialog.contains(container) && !container.contains(dialog);
}

/**
 * Closes an open list or picker on Escape and keeps the key from whatever is
 * around it, such as the dialog it sits in. With several open, only the last
 * one opened closes. A dialog opened on top of them gets the key instead.
 *
 * Dialogs listen on the document in the capture phase, so the key has to be
 * caught one step earlier, on the window.
 */
export function useEscapeToClose(
  open: boolean,
  onClose: () => void,
  containerRef: RefObject<Element | null>,
): void {
  const onCloseRef = useRef(onClose);
  useEffect(() => {
    onCloseRef.current = onClose;
  }, [onClose]);

  useEffect(() => {
    if (!open) return;
    const layer = Symbol("layer");
    openLayers.push(layer);
    const onKeyDown = (event: KeyboardEvent): void => {
      if (event.key !== "Escape") return;
      if (openLayers[openLayers.length - 1] !== layer) return;
      if (isFocusInAnotherDialog(containerRef.current)) return;
      event.preventDefault();
      // Also keeps the key from the other layers, which listen here as well.
      event.stopImmediatePropagation();
      onCloseRef.current();
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.removeEventListener("keydown", onKeyDown, true);
      openLayers.splice(openLayers.indexOf(layer), 1);
    };
  }, [open, containerRef]);
}
