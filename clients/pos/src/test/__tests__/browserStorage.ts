import { vi } from 'vitest';

/** Characters the storage takes, as a browser counts them: keys and values together. */
let room = Infinity;
const closeTabs: (() => void)[] = [];

const used = (): number =>
  Array.from({ length: window.localStorage.length }, (_, i) => window.localStorage.key(i) ?? '').reduce(
    (sum, key) => sum + key.length + (window.localStorage.getItem(key)?.length ?? 0),
    0
  );

/**
 * Makes the one window of a test behave as the storage several tabs share:
 * every change is told to the tabs, and a write that does not fit is refused.
 */
export function shareStorageBetweenTabs(): void {
  room = Infinity;
  const { localStorage } = window;
  const listen = window.addEventListener.bind(window);
  vi.spyOn(window, 'addEventListener').mockImplementation((type: string, heard: EventListenerOrEventListenerObject) => {
    listen(type, heard);
    if (['storage', 'online', 'offline'].includes(type)) closeTabs.push(() => window.removeEventListener(type, heard));
  });
  const tell = (key: string, newValue: string | null): void =>
    queueMicrotask(() => window.dispatchEvent(new StorageEvent('storage', { key, newValue })));
  const { setItem, removeItem } = localStorage;
  vi.spyOn(localStorage, 'setItem').mockImplementation((key, value) => {
    const old = localStorage.getItem(key);
    const grows = value.length + (old === null ? key.length : -old.length);
    if (grows > 0 && used() + grows > room) throw new DOMException('Full', 'QuotaExceededError');
    setItem.call(localStorage, key, value);
    if (old !== value) tell(key, value);
  });
  vi.spyOn(localStorage, 'removeItem').mockImplementation((key) => {
    if (localStorage.getItem(key) === null) return;
    removeItem.call(localStorage, key);
    tell(key, null);
  });
}

/** Leaves room for this many more characters. */
export function leaveRoom(characters: number): void {
  room = used() + characters;
}

/** The tabs opened so far no longer hear of changes, as if they were closed. */
export function closeAllTabs(): void {
  closeTabs.splice(0).forEach((close) => close());
}
