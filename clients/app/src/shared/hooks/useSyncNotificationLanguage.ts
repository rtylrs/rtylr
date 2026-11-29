import { useEffect } from 'react';
import { notificationClient } from '../lib/clients';

const LANGUAGES = new Set(['en', 'ar', 'fr']);

const storageKey = (userId: string) => `rtylr:notification-language:${userId}`;

const readSynced = (userId: string): string | null => {
  try {
    return window.localStorage.getItem(storageKey(userId));
  } catch {
    return null;
  }
};

const writeSynced = (userId: string, language: string) => {
  try {
    window.localStorage.setItem(storageKey(userId), language);
  } catch {
    // Storage can be unavailable (private mode); the next visit tries again.
  }
};

/**
 * Tells the server which language this person reads RTYLR in, so emails and
 * phone notifications written on the server match the Portal. It sends only
 * when the language changed since it last told the server, from this browser.
 */
export function useSyncNotificationLanguage(userId: string | undefined, language: string) {
  useEffect(() => {
    const short = language.split('-')[0];
    if (!userId || !LANGUAGES.has(short) || readSynced(userId) === short) return;
    let cancelled = false;
    Promise.resolve()
      .then(() => notificationClient.updateNotificationProfile({ language: short }))
      .then(() => {
        if (!cancelled) writeSynced(userId, short);
      })
      .catch(() => {
        // Not worth interrupting anyone over; it is retried on the next change or visit.
      });
    return () => {
      cancelled = true;
    };
  }, [userId, language]);
}
