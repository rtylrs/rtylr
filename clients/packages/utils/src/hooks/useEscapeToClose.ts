import { useEffect, useRef } from "react";

/**
 * Closes an open list or picker on Escape and keeps the key from whatever is
 * around it, such as the dialog it sits in.
 *
 * Dialogs listen on the document in the capture phase, so the key has to be
 * caught one step earlier, on the window.
 */
export function useEscapeToClose(open: boolean, onClose: () => void): void {
  const onCloseRef = useRef(onClose);
  useEffect(() => {
    onCloseRef.current = onClose;
  }, [onClose]);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (event: KeyboardEvent): void => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      event.stopPropagation();
      onCloseRef.current();
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [open]);
}
