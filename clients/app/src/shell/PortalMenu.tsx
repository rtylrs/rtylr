import { createContext, useContext, useEffect, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { useTranslation } from 'react-i18next';
import { Menu } from 'lucide-react';

interface PortalMenuValue {
  open: boolean;
  setOpen: (open: boolean) => void;
  /** Where an app that draws its own navigation puts it. */
  slot: HTMLElement | null;
}

const PortalMenuContext = createContext<PortalMenuValue>({
  open: false,
  setOpen: () => undefined,
  slot: null,
});

export const PortalMenuProvider = PortalMenuContext.Provider;
export const usePortalMenu = () => useContext(PortalMenuContext);

/** Opens the app bar and the app's pages on phones and small tablets. */
export function PortalMenuButton() {
  const { t } = useTranslation();
  const { open, setOpen } = usePortalMenu();
  return (
    <button
      type="button"
      className="portal-icon-button portal-menu-button"
      data-portal-menu-button
      onClick={() => setOpen(!open)}
      aria-label={t('common.toggleNavigation')}
      aria-expanded={open}
      aria-controls="portal-app-bar"
    >
      <Menu size={19} />
    </button>
  );
}

/** An app's own navigation, shown in the open menu next to the app bar. */
export function PortalMenuContent({ children }: { children: ReactNode }) {
  const { open, slot } = usePortalMenu();
  return open && slot ? createPortal(children, slot) : null;
}

const SWIPE_DISTANCE = 60;

/**
 * Closes the open menu on Escape, on picking a page, on going back, and on a
 * swipe towards the edge it came from. Listens on the document because an
 * app's own navigation reaches the menu through a portal.
 */
export function usePortalMenuDismiss(open: boolean, rtl: boolean, close: () => void) {
  useEffect(() => {
    if (!open) return;
    let start: { x: number; y: number } | null = null;
    const within = (event: Event, selector: string) =>
      event.target instanceof Element && event.target.closest(selector) !== null;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape' && !event.defaultPrevented) close();
    };
    const onClick = (event: MouseEvent) => {
      if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
      if (within(event, '.portal-menu-panel a[href]')) close();
    };
    const onTouchStart = (event: TouchEvent) => {
      const touch = event.touches.length === 1 ? event.touches[0] : undefined;
      start =
        touch && within(event, '.portal-rail, .portal-menu-panel, .portal-menu-backdrop')
          ? { x: touch.clientX, y: touch.clientY }
          : null;
    };
    const onTouchEnd = (event: TouchEvent) => {
      const touch = event.changedTouches[0];
      if (!start || !touch) return;
      const across = (touch.clientX - start.x) * (rtl ? 1 : -1);
      const along = Math.abs(touch.clientY - start.y);
      start = null;
      if (across >= SWIPE_DISTANCE && across > along * 1.5) close();
    };
    const onTouchCancel = () => {
      start = null;
    };
    window.addEventListener('keydown', onKeyDown);
    window.addEventListener('popstate', close);
    document.addEventListener('click', onClick);
    document.addEventListener('touchstart', onTouchStart, { passive: true });
    document.addEventListener('touchend', onTouchEnd);
    document.addEventListener('touchcancel', onTouchCancel);
    return () => {
      window.removeEventListener('keydown', onKeyDown);
      window.removeEventListener('popstate', close);
      document.removeEventListener('click', onClick);
      document.removeEventListener('touchstart', onTouchStart);
      document.removeEventListener('touchend', onTouchEnd);
      document.removeEventListener('touchcancel', onTouchCancel);
    };
  }, [open, rtl, close]);
}
