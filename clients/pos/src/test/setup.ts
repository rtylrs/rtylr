import 'fake-indexeddb/auto';
import { afterEach, beforeEach } from 'vitest';
import { configure } from '@testing-library/react';
import i18n, { initTestI18n } from './i18n';
import { installFakeLocks } from './fakeLocks';

// A missing or exhausted test response must never fall through to the hosted API.
// Restoring a fetch spy also restores this guard.
globalThis.fetch = async () => {
  throw new Error('Unexpected network request. Mock the transport in this POS test.');
};

await initTestI18n();

// `findBy` and `waitFor` give up after 1 second by default, too soon for a screen
// that loads lazily on a busy CI runner or a laptop busy with builds.
configure({ asyncUtilTimeout: process.env.CI ? 5_000 : 20_000 });

function createMemoryStorage(): Storage {
  const entries = new Map<string, string>();

  return {
    get length() {
      return entries.size;
    },
    clear() {
      entries.clear();
    },
    getItem(key: string) {
      return entries.has(key) ? entries.get(key)! : null;
    },
    key(index: number) {
      return Array.from(entries.keys())[index] ?? null;
    },
    removeItem(key: string) {
      entries.delete(key);
    },
    setItem(key: string, value: string) {
      entries.set(key, String(value));
    },
  };
}

function ensureStorage(name: 'localStorage' | 'sessionStorage') {
  if (typeof window === 'undefined') return;

  try {
    if (window[name]) return;
  } catch {
    // Fall through and define a test storage below.
  }

  Object.defineProperty(window, name, {
    configurable: true,
    value: createMemoryStorage(),
  });
}

function clearCookies() {
  if (typeof document === 'undefined') return;

  const names = new Set(
    document.cookie
      .split(';')
      .map((cookie) => cookie.split('=')[0]?.trim())
      .filter((name): name is string => Boolean(name))
  );
  for (const name of names) {
    document.cookie = `${name}=; Expires=Thu, 01 Jan 1970 00:00:00 GMT; Max-Age=0`;
    document.cookie = `${name}=; Expires=Thu, 01 Jan 1970 00:00:00 GMT; Max-Age=0; path=/`;
    document.cookie = `${name}=; Expires=Thu, 01 Jan 1970 00:00:00 GMT; Max-Age=0; Path=/`;
  }
}

ensureStorage('localStorage');
ensureStorage('sessionStorage');

beforeEach(() => {
  ensureStorage('localStorage');
  ensureStorage('sessionStorage');
  installFakeLocks();
  window.localStorage.clear();
  window.sessionStorage.clear();
  clearCookies();
});

afterEach(async () => {
  if (i18n.language !== 'en') await i18n.changeLanguage('en');
  window.localStorage.clear();
  window.sessionStorage.clear();
  clearCookies();
});
