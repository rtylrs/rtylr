import React, { useCallback, useRef, useState } from 'react';
import { createPortal } from 'react-dom';

interface MovablePlace {
  /** Goes on whichever element holds the content now. */
  slot: (element: HTMLElement | null) => void;
  host: HTMLElement;
  focused: React.RefObject<HTMLElement | null>;
}

/** Where a `<Movable>` is drawn. It can change without the content losing its state or focus. */
export function useMovablePlace(): MovablePlace {
  const [host] = useState(() => {
    const element = document.createElement('div');
    element.className = 'contents';
    return element;
  });
  const focused = useRef<HTMLElement | null>(null);
  const open = useRef<HTMLElement[]>([]);
  const slot = useCallback(
    (element: HTMLElement | null) => {
      if (!element) {
        // The browser closes a popover that leaves the page, without telling React.
        // One without popovers closes nothing, and throws on the selector.
        open.current = [...host.querySelectorAll<HTMLElement>('[popover]')].filter(
          (popover) => typeof popover.showPopover === 'function' && popover.matches(':popover-open')
        );
        return;
      }
      element.append(host);
      const reopen = open.current.filter((popover) => host.contains(popover));
      open.current = [];
      reopen.forEach((popover) => popover.showPopover());
      // Popovers place themselves on resize, and that event came before the move.
      if (host.querySelector('[popover]')) window.dispatchEvent(new Event('resize'));
      // React reports no blur while it swaps the slots, so the field being
      // edited is still recorded here.
      if (focused.current && host.contains(focused.current)) {
        focused.current.focus({ preventScroll: true });
        // Does nothing when the field is already on the screen.
        focused.current.scrollIntoView?.({ block: 'nearest', inline: 'nearest' });
      }
    },
    [host]
  );
  return { slot, host, focused };
}

/** Rendered once, after every element that may hold it. */
export const Movable: React.FC<{ place: MovablePlace; children: React.ReactNode }> = ({
  place: { host, focused },
  children,
}) =>
  createPortal(
    <div
      className="contents"
      onFocus={(event) => {
        focused.current = event.target;
      }}
      onBlur={() => {
        focused.current = null;
      }}
    >
      {children}
    </div>,
    host
  );
