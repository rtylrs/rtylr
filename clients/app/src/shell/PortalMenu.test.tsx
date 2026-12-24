import { useCallback, useState } from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import {
  PortalMenuButton,
  PortalMenuContent,
  PortalMenuProvider,
  usePortalMenuDismiss,
} from './PortalMenu';

vi.mock('react-i18next', () => ({ useTranslation: () => ({ t: (key: string) => key }) }));

function Shell({ rtl = false }: { rtl?: boolean }) {
  const [open, setOpen] = useState(false);
  const [slot, setSlot] = useState<HTMLElement | null>(null);
  usePortalMenuDismiss(
    open,
    rtl,
    useCallback(() => setOpen(false), [])
  );
  return (
    <PortalMenuProvider value={{ open, setOpen, slot }}>
      <PortalMenuButton />
      <nav className="portal-rail">
        <a href="#finance">Finance</a>
      </nav>
      {open && <div className="portal-menu-panel" ref={setSlot} />}
      <PortalMenuContent>
        <a href="#leads">Leads</a>
        <button type="button">Fold</button>
      </PortalMenuContent>
      <p>Page</p>
    </PortalMenuProvider>
  );
}

const isOpen = () => screen.queryByRole('link', { name: 'Leads' }) !== null;

function openMenu(rtl = false) {
  render(<Shell rtl={rtl} />);
  fireEvent.click(screen.getByRole('button', { name: 'common.toggleNavigation' }));
  expect(isOpen()).toBe(true);
}

function swipe(target: Element, by: { x: number; y?: number }) {
  const from = { clientX: 200, clientY: 200 };
  const to = { clientX: 200 + by.x, clientY: 200 + (by.y ?? 0) };
  fireEvent.touchStart(target, { touches: [from] });
  fireEvent.touchEnd(target, { changedTouches: [to] });
}

describe('the phone menu', () => {
  it('says whether it is open', () => {
    render(<Shell />);
    const button = screen.getByRole('button', { name: 'common.toggleNavigation' });
    expect(button).toHaveAttribute('aria-expanded', 'false');
    fireEvent.click(button);
    expect(button).toHaveAttribute('aria-expanded', 'true');
  });

  it('closes when a page is picked from an app that draws its own navigation', () => {
    openMenu();
    fireEvent.click(screen.getByRole('link', { name: 'Leads' }));
    expect(isOpen()).toBe(false);
  });

  it('stays open when an app is picked, a group is folded or a page opens in a new tab', () => {
    openMenu();
    fireEvent.click(screen.getByRole('link', { name: 'Finance' }));
    fireEvent.click(screen.getByRole('button', { name: 'Fold' }));
    fireEvent.click(screen.getByRole('link', { name: 'Leads' }), { ctrlKey: true });
    expect(isOpen()).toBe(true);
  });

  it('closes on Escape, unless something above it took the key', () => {
    openMenu();
    const taken = (event: KeyboardEvent) => event.preventDefault();
    document.addEventListener('keydown', taken);
    fireEvent.keyDown(document.body, { key: 'Escape' });
    expect(isOpen()).toBe(true);
    document.removeEventListener('keydown', taken);
    fireEvent.keyDown(document.body, { key: 'Escape' });
    expect(isOpen()).toBe(false);
  });

  it('closes when the person goes back', () => {
    openMenu();
    fireEvent.popState(window);
    expect(isOpen()).toBe(false);
  });

  it.each([
    { rtl: false, away: -90 },
    { rtl: true, away: 90 },
  ])('closes on a swipe towards its own edge (rtl: $rtl)', ({ rtl, away }) => {
    openMenu(rtl);
    const link = screen.getByRole('link', { name: 'Leads' });
    swipe(link, { x: -away });
    swipe(link, { x: away / 3 });
    swipe(link, { x: away, y: 120 });
    swipe(screen.getByText('Page'), { x: away });
    expect(isOpen()).toBe(true);
    swipe(link, { x: away });
    expect(isOpen()).toBe(false);
  });
});
