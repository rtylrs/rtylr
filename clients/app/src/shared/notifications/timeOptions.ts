import { useTranslation } from 'react-i18next';
import { useNotificationPreferences } from '../hooks/queries/useNotificationPreferences';
import type { TimeOption } from './TimeMenu';
import { pausePresets, safeZone, shortWhen, snoozePresets } from './when';

/** The zone the reader's times are in: their saved one, else the browser's. */
export function useReaderZone(): string {
  const { data } = useNotificationPreferences();
  return safeZone(data?.delivery.timezone);
}

/** Snooze choices for right now, labelled in the reader's language. */
export function useSnoozeOptions(zone: string): () => TimeOption[] {
  const { t, i18n } = useTranslation();
  return () => {
    const now = new Date();
    return snoozePresets(now, zone).map(({ key, at }) => ({
      key,
      at,
      label: t(`notifications.time.snooze.${key}`),
      hint: shortWhen(at, zone, i18n.language, now),
    }));
  };
}

/** Pause choices for right now. */
export function usePauseOptions(zone: string): () => TimeOption[] {
  const { t, i18n } = useTranslation();
  return () => {
    const now = new Date();
    return pausePresets(now, zone).map(({ key, at }) => ({
      key,
      at,
      label: t(`notifications.time.pause.${key}`),
      hint: shortWhen(at, zone, i18n.language, now),
    }));
  };
}
